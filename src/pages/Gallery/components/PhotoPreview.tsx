import { memo, useState, useCallback, useRef, useEffect } from "react";
import { Tag, Dropdown, Button, Space, message, Spin } from "antd";
import {
  DeleteOutlined,
  ExportOutlined,
  FolderOpenOutlined,
  InfoCircleOutlined,
  ZoomInOutlined,
  ZoomOutOutlined,
  RotateLeftOutlined,
  RotateRightOutlined,
  ExpandOutlined,
} from "@ant-design/icons";
import { invoke } from "@tauri-apps/api/core";
import { Photo } from "../../../stores/photoStore";
import { InstalledAppInfo } from "../../../services/projectService";
import { projectService } from "../../../services/projectService";
import { colors } from "../../../styles/theme";
import StarRating from "./StarRating";

interface PhotoPreviewProps {
  photo: Photo | null;
  onRate: (rating: number) => void;
  onDelete: () => void;
  onViewDetail: () => void;
  installedApps: InstalledAppInfo[];
}

function PhotoPreviewInner({ photo, onRate, onDelete, onViewDetail, installedApps }: PhotoPreviewProps) {
  const [zoom, setZoom] = useState(1);
  const [rotation, setRotation] = useState(0);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [fullImageLoaded, setFullImageLoaded] = useState(false);
  const [useFullImage, setUseFullImage] = useState(false);
  const [dragging, setDragging] = useState(false);
  const dragRef = useRef({ startX: 0, startY: 0, panX: 0, panY: 0 });
  const containerRef = useRef<HTMLDivElement>(null);

  // 切换照片时重置
  useEffect(() => {
    setZoom(1);
    setRotation(0);
    setPan({ x: 0, y: 0 });
    setFullImageLoaded(false);
    setUseFullImage(false);
  }, [photo?.id]);

  // 通过 Rust 命令加载原图
  const fullImageSrc = useRef("");
  useEffect(() => {
    if (!photo) return;
    let cancelled = false;
    (async () => {
      try {
        const data = await invoke<string>("get_image_data", { filepath: photo.filepath });
        if (!cancelled) { fullImageSrc.current = data; setUseFullImage(true); }
      } catch { /* 回退到缩略图 */ }
      if (!cancelled) setFullImageLoaded(true);
    })();
    return () => { cancelled = true; };
  }, [photo?.filepath]);

  if (!photo) {
    return (
      <div style={{ display: "flex", alignItems: "center", justifyContent: "center", height: "100%", color: colors.textMuted }}>
        <p>从下方胶片条选择照片</p>
      </div>
    );
  }

  // 图片源：原图 > 缩略图
  const imgSrc = (useFullImage && fullImageSrc.current) || photo.thumbnail_data || "";

  const handleOpenDefault = async () => {
    try { await projectService.openWith(photo.filepath); } catch { message.error("打开失败"); }
  };

  const handleOpenWith = async (appPath: string) => {
    try { await projectService.openWith(photo.filepath, appPath || undefined); } catch { message.error("打开失败"); }
  };

  // ─── Zoom ───
  const handleWheel = useCallback((e: React.WheelEvent) => {
    e.preventDefault();
    setZoom((z) => Math.max(0.1, Math.min(10, z + (e.deltaY > 0 ? -0.1 : 0.1))));
  }, []);

  // ─── Drag ───
  const handleMouseDown = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setDragging(true);
    dragRef.current = { startX: e.clientX, startY: e.clientY, panX: pan.x, panY: pan.y };
  }, [pan]);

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
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [dragging]);

  const handleZoomIn = () => setZoom((z) => Math.min(10, z + 0.25));
  const handleZoomOut = () => setZoom((z) => Math.max(0.1, z - 0.25));
  const handleFitScreen = () => { setZoom(1); setRotation(0); setPan({ x: 0, y: 0 }); };
  const handleRotateRight = () => setRotation((r) => (r + 90) % 360);
  const handleRotateLeft = () => setRotation((r) => (r - 90 + 360) % 360);
  const handleDoubleClick = () => { setZoom(zoom === 1 ? 2 : 1); setPan({ x: 0, y: 0 }); };

  // EXIF 摘要
  const exifParts: string[] = [];
  if (photo.aperture) exifParts.push(`f/${photo.aperture}`);
  if (photo.shutter_speed) exifParts.push(photo.shutter_speed);
  if (photo.iso) exifParts.push(`ISO ${photo.iso}`);
  if (photo.focal_length) exifParts.push(`${photo.focal_length}mm`);
  if (photo.width && photo.height) exifParts.push(`${photo.width}×${photo.height}`);

  return (
    <div style={{ flex: 1, position: "relative", background: colors.bgPage, overflow: "hidden", minHeight: 0 }}>
      {/* ─── 图片容器框 ─── */}
      <div
        ref={containerRef}
        onWheel={handleWheel}
        onMouseDown={handleMouseDown}
        style={{
          position: "absolute",
          inset: 0,
          display: "flex", alignItems: "center", justifyContent: "center",
          cursor: zoom > 1 ? (dragging ? "grabbing" : "grab") : "default",
        }}
      >
        {!fullImageLoaded ? (
          <Spin tip="加载原图..." />
        ) : (
          <div
            onDoubleClick={handleDoubleClick}
            style={{
              transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom}) rotate(${rotation}deg)`,
              transformOrigin: "center center",
              transition: dragging ? "none" : "transform 0.15s ease-out",
              maxWidth: zoom === 1 ? "100%" : "none",
              maxHeight: zoom === 1 ? "100%" : "none",
            }}
          >
            <img
              src={imgSrc}
              alt={photo.filename}
              draggable={false}
              style={{
                display: "block",
                maxWidth: "100%",
                maxHeight: "100%",
              }}
            />
          </div>
        )}
      </div>

      {/* ─── 叠加层 ─── */}

      {/* 缩放比例指示器 */}
      <div style={{ position: "absolute", top: 8, left: "50%", transform: "translateX(-50%)", background: "rgba(0,0,0,0.7)", borderRadius: 4, padding: "2px 10px", fontSize: 12, color: colors.textSecondary, zIndex: 10 }}>
        {Math.round(zoom * 100)}%{rotation > 0 && ` · ${rotation}°`}
      </div>

      {/* 左上角：文件信息 */}
      <div style={{ position: "absolute", top: 36, left: 12, display: "flex", alignItems: "center", gap: 8, zIndex: 10 }}>
        <Tag color={photo.file_type === "raw" ? "orange" : photo.file_type === "jpg" ? "blue" : "green"}>
          {photo.file_type.toUpperCase()}
        </Tag>
        <span style={{ color: colors.textPrimary, fontSize: 13, textShadow: "0 1px 3px rgba(0,0,0,0.8)" }}>
          {photo.filename}
        </span>
      </div>

      {/* 右上角：工具栏 */}
      <div style={{ position: "absolute", top: 12, right: 12, zIndex: 10 }}>
        <Space>
          <Button.Group size="small">
            <Button icon={<ZoomOutOutlined />} onClick={handleZoomOut} title="缩小" />
            <Button icon={<ZoomInOutlined />} onClick={handleZoomIn} title="放大" />
            <Button icon={<ExpandOutlined />} onClick={handleFitScreen} title="适合屏幕" />
          </Button.Group>
          <Button.Group size="small">
            <Button icon={<RotateLeftOutlined />} onClick={handleRotateLeft} title="左转 90°" />
            <Button icon={<RotateRightOutlined />} onClick={handleRotateRight} title="右转 90°" />
          </Button.Group>
          <Button size="small" icon={<FolderOpenOutlined />} onClick={handleOpenDefault}>打开</Button>
          <Dropdown
            menu={{
              items: [
                { key: "default", label: "系统默认查看器", onClick: () => handleOpenWith("") },
                { type: "divider" },
                ...installedApps.map((app) => ({ key: app.name, label: app.name, onClick: () => handleOpenWith(app.name) })),
              ],
            }}
            trigger={["click"]}
          >
            <Button size="small" icon={<ExportOutlined />}>用其他软件打开</Button>
          </Dropdown>
          <Button size="small" icon={<InfoCircleOutlined />} onClick={onViewDetail}>详情</Button>
          <Button size="small" danger icon={<DeleteOutlined />} onClick={onDelete}>删除</Button>
        </Space>
      </div>

      {/* 左下角：星级评分 */}
      <div style={{ position: "absolute", bottom: 12, left: 12, zIndex: 10 }}>
        <StarRating value={photo.rating} onChange={onRate} size="large" />
      </div>

      {/* 右下角：EXIF */}
      {exifParts.length > 0 && (
        <div style={{ position: "absolute", bottom: 12, right: 12, background: "rgba(0,0,0,0.6)", borderRadius: 6, padding: "4px 10px", zIndex: 10 }}>
          <span style={{ color: colors.textSecondary, fontSize: 12 }}>{exifParts.join(" · ")}</span>
        </div>
      )}
    </div>
  );
}

export default memo(PhotoPreviewInner);
