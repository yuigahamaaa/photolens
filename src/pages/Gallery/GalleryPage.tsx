/**
 * 图库页面 — 逐步重建版
 * Step 1: 验证基本渲染
 */

import { useEffect, useState, useCallback, useRef } from "react";
import { Spin, Empty, Select, Button, Space, Dropdown, message, Modal } from "antd";
import { FolderOpenOutlined, ExportOutlined, DeleteOutlined, ScanOutlined, LoadingOutlined, BranchesOutlined, MoreOutlined } from "@ant-design/icons";
import { invoke } from "@tauri-apps/api/core";
import { usePhotoStore } from "../../stores/photoStore";
import { useAppStore } from "../../stores/appStore";
import { photoService } from "../../services/photoService";
import { projectService, InstalledAppInfo } from "../../services/projectService";
import { faceService } from "../../services/faceService";
import { versionService } from "../../services/versionService";
import { colors } from "../../styles/theme";
import { GALLERY_POLL_INTERVAL_MS, GALLERY_POLL_TIMEOUT_MS } from "../../constants";
import { listen } from "@tauri-apps/api/event";
import StatsBar from "./components/StatsBar";
import StarRating from "./components/StarRating";
import VersionPanel from "./components/VersionPanel";

function GalleryPage() {
  const currentProject = useAppStore((s) => s.currentProject);

  const photos = usePhotoStore((s) => s.photos);
  const total = usePhotoStore((s) => s.total);
  const page = usePhotoStore((s) => s.page);
  const pageSize = usePhotoStore((s) => s.pageSize);
  const stats = usePhotoStore((s) => s.stats);
  const filterFileType = usePhotoStore((s) => s.filterFileType);
  const filterMinRating = usePhotoStore((s) => s.filterMinRating);
  const previewIndex = usePhotoStore((s) => s.previewIndex);

  const setPhotos = usePhotoStore((s) => s.setPhotos);
  const setPage = usePhotoStore((s) => s.setPage);
  const setStats = usePhotoStore((s) => s.setStats);
  const setFilter = usePhotoStore((s) => s.setFilter);
  const setPreviewIndex = usePhotoStore((s) => s.setPreviewIndex);


  const [loading, setLoading] = useState(false);
  const [fullImgSrc, setFullImgSrc] = useState("");
  const [fullImgLoading, setFullImgLoading] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [rotation, setRotation] = useState(0);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [installedApps, setInstalledApps] = useState<InstalledAppInfo[]>([]);
  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const wheelAccRef = useRef(0);   // 滚轮切图累加器
  const zoomAccRef = useRef(0);    // 滚轮缩放累加器
  const filmstripRef = useRef<HTMLDivElement>(null);
  const preloadCacheRef = useRef<Map<string, string>>(new Map());
  const [dragging, setDragging] = useState(false);
  const dragRef = useRef({ startX: 0, startY: 0, panX: 0, panY: 0 });
  const [faceScanning, setFaceScanning] = useState(false);
  const [versionPanelVisible, setVersionPanelVisible] = useState(false);

  const photosLengthRef = useRef(photos.length);
  photosLengthRef.current = photos.length;

  const loadGallery = useCallback(async () => {
    if (!currentProject) return;
    setLoading(true);
    try {
      const result = await photoService.getGallery({
        project_id: currentProject.id,
        file_type: filterFileType ?? undefined,
        min_rating: filterMinRating > 0 ? filterMinRating : undefined,
        page,
        size: pageSize,
      });
      setPhotos(result.photos, result.total);
    } catch (err) {
      console.error("加载图库失败:", err);
    } finally {
      setLoading(false);
    }
  }, [currentProject?.id, filterFileType, filterMinRating, page, pageSize, setPhotos]);

  const loadStats = useCallback(async () => {
    if (!currentProject) return;
    try {
      const s = await photoService.getStats(currentProject.id);
      setStats(s);
    } catch (err) {
      console.error("加载统计失败:", err);
    }
  }, [currentProject?.id, setStats]);

  useEffect(() => {
    if (currentProject) {
      preloadCacheRef.current.clear();
      if (page !== 1) { setPage(1); return; }
      loadGallery();
      loadStats();
    }
  }, [currentProject?.id, page, filterFileType, filterMinRating, setPage]);

  useEffect(() => {
    if (!currentProject) return;
    const interval = setInterval(() => {
      if (photosLengthRef.current === 0) { loadGallery(); loadStats(); }
    }, GALLERY_POLL_INTERVAL_MS);
    const timeout = setTimeout(() => clearInterval(interval), GALLERY_POLL_TIMEOUT_MS);
    return () => { clearInterval(interval); clearTimeout(timeout); };
  }, [currentProject?.id]);

  useEffect(() => {
    if (!currentProject) return;
    const unlisten = listen<number>("import-completed", (event) => {
      if (event.payload === currentProject.id) { loadGallery(); loadStats(); }
    });
    return () => { unlisten.then((fn) => fn()); };
  }, [currentProject?.id, loadGallery, loadStats]);

  const handleRate = useCallback(async (rating: number) => {
    const photo = photos[previewIndex];
    if (!photo) return;
    console.log(`[handleRate] photo=${photo.id} rating=${rating}`);
    // 乐观更新：先改 UI
    const updated = photos.map((p, i) => i === previewIndex ? { ...p, rating } : p);
    setPhotos(updated, total);
    try {
      await photoService.updateRating(photo.id, rating);
      console.log(`[handleRate] API success`);
    } catch (e) {
      console.error(`[handleRate] API fail, revert:`, e);
      setPhotos(photos, total);
    }
  }, [photos, previewIndex, total, setPhotos]);

  const handleDelete = useCallback(() => {
    if (!photos[previewIndex]) return;
    setDeleteModalOpen(true);
  }, [photos, previewIndex]);

  const confirmDelete = useCallback(async () => {
    const photo = photos[previewIndex];
    if (!photo) return;
    setDeleteModalOpen(false);
    try {
      await photoService.deletePhoto(photo.id, !!photo.paired_id, false);
      loadGallery();
      loadStats();
      if (previewIndex >= photos.length - 1) setPreviewIndex(Math.max(0, photos.length - 2));
    } catch {
      message.error("删除失败");
    }
  }, [photos, previewIndex, setPreviewIndex, loadGallery, loadStats]);

  // 加载原图（优先读缓存）
  useEffect(() => {
    const photo = photos[previewIndex];
    if (!photo) { setFullImgSrc(""); return; }
    // 缓存命中：直接使用，无需 loading
    const cached = preloadCacheRef.current.get(photo.filepath);
    if (cached) { setFullImgSrc(cached); setFullImgLoading(false); return; }
    let cancelled = false;
    setFullImgLoading(true);
    invoke<string>("get_image_data", { filepath: photo.filepath })
      .then((data) => { if (!cancelled) { setFullImgSrc(data); preloadCacheRef.current.set(photo.filepath, data); } })
      .catch(() => { if (!cancelled) setFullImgSrc(""); })
      .finally(() => { if (!cancelled) setFullImgLoading(false); });
    return () => { cancelled = true; };
  }, [photos, previewIndex]);

  // 后台预加载所有原图（gallery 加载完成后悄悄启动，不阻塞 UI）
  useEffect(() => {
    if (!currentProject || photos.length === 0) return;
    let cancelled = false;
    const cache = preloadCacheRef.current;

    const loadOne = async (filepath: string) => {
      if (cancelled || cache.has(filepath)) return;
      try {
        const data = await invoke<string>("get_image_data", { filepath });
        if (!cancelled) cache.set(filepath, data);
      } catch { /* 跳过加载失败 */ }
    };

    // 延迟 200ms 启动，确保 gallery 已渲染完成
    const timer = setTimeout(() => {
      (async () => {
        // 第一优先：当前 ±3 张
        const idx = usePhotoStore.getState().previewIndex;
        const nearby: string[] = [];
        for (let d = 0; d <= 3; d++) {
          if (idx - d >= 0) nearby.push(photos[idx - d].filepath);
          if (d > 0 && idx + d < photos.length) nearby.push(photos[idx + d].filepath);
        }
        for (const fp of nearby) await loadOne(fp);
        // 第二优先：其余全部
        for (const p of photos) await loadOne(p.filepath);
      })();
    }, 200);

    return () => { cancelled = true; clearTimeout(timer); };
  }, [photos, currentProject]);

  // 切换照片时重置变换
  useEffect(() => { setZoom(1); setRotation(0); setPan({ x: 0, y: 0 }); }, [previewIndex]);

  // 胶片条自动滚动到当前选中项
  useEffect(() => {
    const strip = filmstripRef.current;
    if (!strip) return;
    const thumb = strip.children[previewIndex] as HTMLElement | undefined;
    if (!thumb) return;
    const stripRect = strip.getBoundingClientRect();
    const thumbRect = thumb.getBoundingClientRect();
    if (thumbRect.left < stripRect.left || thumbRect.right > stripRect.right) {
      thumb.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
    }
  }, [previewIndex]);

  // 拖拽
  const handleMouseDown = useCallback((e: React.MouseEvent) => {
    if (zoom === 1) return;
    e.preventDefault();
    setDragging(true);
    dragRef.current = { startX: e.clientX, startY: e.clientY, panX: pan.x, panY: pan.y };
  }, [zoom, pan]);

  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: MouseEvent) => {
      setPan({
        x: dragRef.current.panX + e.clientX - dragRef.current.startX,
        y: dragRef.current.panY + e.clientY - dragRef.current.startY,
      });
    };
    const onUp = () => setDragging(false);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => { window.removeEventListener("mousemove", onMove); window.removeEventListener("mouseup", onUp); };
  }, [dragging]);

  const handleWheel = useCallback((e: React.WheelEvent) => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      // Ctrl+滚轮：累积缩放（阈值 50，倍率 1.1）
      // deltaY < 0 = 往前滚 = 放大，deltaY > 0 = 往后滚 = 缩小
      zoomAccRef.current += e.deltaY;
      const zoomThreshold = 50;
      if (Math.abs(zoomAccRef.current) >= zoomThreshold) {
        const dir = Math.sign(zoomAccRef.current);
        zoomAccRef.current = 0;
        setZoom((z) => {
          const newZ = dir > 0 ? z / 1.1 : z * 1.1;
          return Math.max(0.1, Math.min(20, Math.round(newZ * 100) / 100));
        });
        setPan({ x: 0, y: 0 });
      }
    } else {
      // 滚轮切图（累积 delta，方向切换清零，阈值 100）
      const prev = wheelAccRef.current;
      wheelAccRef.current += e.deltaY;
      if (prev !== 0 && Math.sign(wheelAccRef.current) !== Math.sign(prev)) {
        wheelAccRef.current = e.deltaY; // 方向切换，重置
      }
      const navThreshold = 100;
      if (Math.abs(wheelAccRef.current) >= navThreshold) {
        wheelAccRef.current = 0;
        const step = e.deltaY > 0 ? 1 : -1;
        const next = Math.max(0, Math.min(photos.length - 1, previewIndex + step));
        setPreviewIndex(next);
      }
    }
  }, [photos.length, previewIndex, setPreviewIndex]);

  const handleFitScreen = useCallback(() => {
    setZoom(1); setRotation(0); setPan({ x: 0, y: 0 });
  }, []);

  const handleDoubleClick = useCallback(() => {
    setZoom((z) => z === 1 ? 1.5 : 1);
    setPan({ x: 0, y: 0 });
  }, []);

  // 加载已安装的图片软件
  useEffect(() => {
    (async () => {
      try {
        const keywords = ['Photoshop', 'Lightroom', 'Capture One', 'PixelCake', '像素蛋糕', 'Affinity', 'GIMP', 'DxO', 'Luminar', 'ON1', 'RawTherapee', 'darktable'];
        const all: InstalledAppInfo[] = [];
        for (const kw of keywords) {
          try {
            const r = await invoke<InstalledAppInfo[]>('search_installed_apps', { name: kw });
            if (Array.isArray(r)) all.push(...r);
          } catch { /* skip */ }
        }
        setInstalledApps(all.filter((a, i, s) => i === s.findIndex(x => x.name === a.name)));
      } catch { /* ignore */ }
    })();
  }, []);

  // 用系统默认方式打开
  const handleOpenDefault = useCallback(async () => {
    const photo = photos[previewIndex];
    if (!photo) return;
    try { await projectService.openWith(photo.filepath); } catch { message.error("打开失败"); }
  }, [photos, previewIndex]);

  // 用指定软件打开（同时自动启动版本链监听）
  const handleOpenWith = useCallback(async (appName: string) => {
    const photo = photos[previewIndex];
    if (!photo) return;
    try {
      await projectService.openWith(photo.filepath, appName || undefined);
      // 自动启动导出目录监听（如果尚未启动）
      if (currentProject) {
        try {
          const status = await versionService.getWatcherStatus();
          if (!status.running) {
            await versionService.startWatcher(currentProject.id);
          }
        } catch { /* 监听启动失败不影响打开 */ }
      }
    } catch { message.error("打开失败"); }
  }, [photos, previewIndex, currentProject]);

  // 键盘快捷键
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      const photo = photos[previewIndex];
      switch (e.key) {
        case "ArrowLeft": e.preventDefault(); setPreviewIndex(Math.max(0, previewIndex - 1)); break;
        case "ArrowRight": e.preventDefault(); setPreviewIndex(Math.min(photos.length - 1, previewIndex + 1)); break;
        case "1": case "2": case "3": case "4": case "5": e.preventDefault(); if (photo) handleRate(parseInt(e.key)); break;
        case "0": e.preventDefault(); if (photo) handleRate(0); break;
        case "Delete": case "Backspace": e.preventDefault(); handleDelete(); break;
        case "Escape": e.preventDefault(); setZoom(1); setRotation(0); setPan({ x: 0, y: 0 }); break;
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [photos, previewIndex, setPreviewIndex, handleRate, handleDelete]);

  if (!currentProject) {
    return <div style={{ color: colors.textMuted, textAlign: "center", padding: 40 }}>请先打开项目</div>;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", background: colors.bgPage, overflow: "hidden" }}>
      <div style={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 10, padding: "6px 14px", background: colors.bgContent, borderBottom: `1px solid ${colors.border}`, flexShrink: 0 }}>
        {stats && <StatsBar stats={stats} compact />}
        <div style={{ flex: 1 }} />
        <Select
          placeholder="文件类型" allowClear style={{ width: 90 }} size="small"
          value={filterFileType ?? undefined}
          onChange={(v) => setFilter(currentProject?.id ?? null, v || null, filterMinRating)}
          options={[{ label: "RAW", value: "raw" }, { label: "JPG", value: "jpg" }, { label: "修图", value: "edited" }]}
        />
        <Select
          style={{ width: 80 }} size="small"
          value={filterMinRating}
          onChange={(v) => setFilter(currentProject?.id ?? null, filterFileType, v)}
          options={[
            { label: "全部", value: 0 }, { label: "1★+", value: 1 }, { label: "2★+", value: 2 },
            { label: "3★+", value: 3 }, { label: "4★+", value: 4 }, { label: "5★", value: 5 },
          ]}
        />
        <Space size={4}>
          <Button size="small" onClick={() => setZoom((z) => Math.min(20, Math.round((z + 0.15) * 100) / 100))}>+</Button>
          <Button size="small" onClick={() => setZoom((z) => Math.max(0.1, Math.round((z - 0.15) * 100) / 100))}>-</Button>
          <Button size="small" onClick={handleFitScreen}>适合</Button>
        </Space>
        <Button size="small" icon={<FolderOpenOutlined />} onClick={handleOpenDefault} disabled={!photos[previewIndex]}>打开</Button>
        <Button size="small" icon={<DeleteOutlined />} onClick={handleDelete} disabled={!photos[previewIndex]} danger>删除</Button>
        <Dropdown
          menu={{
            items: [
              {
                key: "openWith",
                label: "用其他软件打开",
                icon: <ExportOutlined />,
                disabled: !photos[previewIndex],
                children: [
                  { key: "default", label: "系统默认查看器", onClick: () => handleOpenWith("") },
                  { type: "divider" },
                  ...installedApps.length > 0
                    ? installedApps.map((a) => ({ key: a.name, label: a.name, onClick: () => handleOpenWith(a.name) }))
                    : [{ key: "none", label: "未找到图片软件", disabled: true }],
                ],
              },
              {
                key: "versionChain",
                label: "版本链",
                icon: <BranchesOutlined />,
                onClick: () => setVersionPanelVisible((v) => !v),
              },
              {
                key: "faceClassification",
                label: faceScanning ? "识别中..." : "人脸分类",
                icon: faceScanning ? <LoadingOutlined /> : <ScanOutlined />,
                disabled: faceScanning,
                onClick: async () => {
                  if (!currentProject) return;
                  setFaceScanning(true);
                  try {
                    await faceService.startClassification(currentProject.id);
                    const unlisten = await listen("face-completed", (event: any) => {
                      const { success, message: msg } = event.payload;
                      setFaceScanning(false);
                      if (success) {
                        message.success(msg || "人脸分类完成");
                      } else {
                        message.error(msg || "人脸分类失败");
                      }
                      unlisten();
                    });
                  } catch (err) {
                    setFaceScanning(false);
                    if (String(err).includes("取消")) {
                      message.info("已取消人脸分类");
                    } else {
                      message.error(`人脸分类失败: ${err}`);
                    }
                  }
                },
              },
            ],
          }}
          trigger={["click"]}
        >
          <Button size="small" icon={<MoreOutlined />}>更多</Button>
        </Dropdown>
        <span style={{ color: colors.textSecondary, fontSize: 12 }}>
          {photos.length > 0 ? `第 ${previewIndex + 1}/${photos.length} 张 · 共 ${total} 张照片` : "无照片"}
          {zoom !== 1 && <span style={{ marginLeft: 8 }}>{Math.round(zoom * 100)}%</span>}
          {rotation > 0 && <span style={{ marginLeft: 4 }}>{rotation}°</span>}
        </span>
      </div>

      {/* 版本链面板 */}
      <VersionPanel
        photoId={photos[previewIndex]?.id ?? null}
        photoFilename={photos[previewIndex]?.filename}
        projectId={currentProject?.id ?? null}
        visible={versionPanelVisible}
      />

      {/* 大图预览区 */}
      <div
        style={{ flex: 1, position: "relative", display: "flex", alignItems: "center", justifyContent: "center", background: colors.bgPage, overflow: "hidden", minHeight: 0 }}
        onWheel={handleWheel}
      >
        <Spin spinning={loading || fullImgLoading}>
          {photos.length === 0 && !loading ? (
            <Empty description={<span style={{ color: colors.textMuted }}>当前项目没有照片</span>} />
          ) : photos[previewIndex] ? (
            <div
              onMouseDown={handleMouseDown}
              onDoubleClick={handleDoubleClick}
              style={{
                transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom}) rotate(${rotation}deg)`,
                transformOrigin: "center center",
                transition: dragging ? "none" : "transform 0.1s",
                cursor: zoom > 1 ? (dragging ? "grabbing" : "grab") : "default",
              }}
            >
              <img
                src={fullImgSrc || photos[previewIndex].thumbnail_data || undefined}
                alt={photos[previewIndex].filename}
                draggable={false}
                style={{ display: "block", maxWidth: zoom === 1 ? "100%" : "none", maxHeight: zoom === 1 ? "60vh" : "none" }}
              />
            </div>
          ) : null}
        </Spin>

        {/* 左下角星级评分 */}
        {photos[previewIndex] && (
          <div style={{ position: "absolute", bottom: 12, left: 12, zIndex: 10 }}>
            <StarRating value={photos[previewIndex].rating} onChange={handleRate} size="large" />
          </div>
        )}
      </div>

      <style>{`
        .filmstrip-thumb { position: relative; }
        .filmstrip-thumb .filmstrip-tooltip {
          position: absolute;
          bottom: calc(100% + 4px);
          left: 50%;
          transform: translateX(-50%);
          background: rgba(0, 0, 0, 0.8);
          color: #fff;
          padding: 4px 8px;
          border-radius: 4px;
          font-size: 12px;
          white-space: nowrap;
          pointer-events: none;
          opacity: 0;
          transition: opacity 0.2s;
          z-index: 10;
        }
        .filmstrip-thumb:hover .filmstrip-tooltip { opacity: 1; }
        .skeleton-pulse {
          animation: skeleton-pulse 1.5s ease-in-out infinite;
        }
        @keyframes skeleton-pulse {
          0%, 100% { opacity: 0.4; }
          50% { opacity: 0.15; }
        }
      `}</style>
      <div ref={filmstripRef} style={{ height: 88, display: "flex", overflowX: "auto", gap: 3, padding: "6px 12px", background: colors.bgContent, borderTop: `1px solid ${colors.border}`, flexShrink: 0 }}>
        {photos.map((photo, i) => (
          <div
            key={photo.id}
            className="filmstrip-thumb"
            onClick={() => setPreviewIndex(i)}
            style={{
              width: 72, height: 72, flexShrink: 0, borderRadius: 6, overflow: "visible",
              cursor: "pointer",
              opacity: i === previewIndex ? 1 : 0.6,
              transition: "all 0.2s ease",
            }}
          >
            <div style={{
              width: "100%", height: "100%", borderRadius: 6, overflow: "hidden",
              border: i === previewIndex ? `2px solid ${colors.primary}` : "2px solid transparent",
            }}>
              {photo.thumbnail_data ? (
                <img src={photo.thumbnail_data} alt={photo.filename} loading="lazy" style={{ width: "100%", height: "100%", objectFit: "cover" }} />
              ) : (
                <div className="skeleton-pulse" style={{ width: "100%", height: "100%", background: colors.bgThumbnail }} />
              )}
            </div>
            <div className="filmstrip-tooltip">{photo.filename}</div>
          </div>
        ))}
      </div>

      {/* 删除确认弹窗 */}
      <Modal
        title="确认删除"
        open={deleteModalOpen}
        onOk={confirmDelete}
        onCancel={() => setDeleteModalOpen(false)}
        okText="删除"
        okType="danger"
        cancelText="取消"
        afterOpenChange={(open) => {
          if (open) {
            // 自动聚焦确认按钮，支持回车确认
            setTimeout(() => {
              const okBtn = document.querySelector('.ant-modal-confirm-btns .ant-btn-primary, .ant-modal-footer .ant-btn-danger');
              if (okBtn instanceof HTMLElement) okBtn.focus();
            }, 50);
          }
        }}
      >
        <p>确定要删除「{photos[previewIndex]?.filename}」吗？</p>
        {photos[previewIndex]?.paired_id && <p style={{ color: colors.textMuted }}>将同时删除配对文件</p>}
      </Modal>
    </div>
  );
}

export default GalleryPage;
