/**
 * 版本链面板 — 显示当前照片的外部软件处理版本
 *
 * 功能：
 * - 显示版本链列表（版本号、文件名、处理软件、时间）
 * - 手动关联版本文件
 * - 导出原图 + 最新版本
 * - 取消关联
 */

import { useEffect, useState, useCallback } from "react";
import { Button, List, Tag, Space, message, Popconfirm, Empty, Badge } from "antd";
import {
  LinkOutlined,
  DisconnectOutlined,
  ExportOutlined,
  PlayCircleOutlined,
  PauseCircleOutlined,
} from "@ant-design/icons";
import { versionService, PhotoVersion, WatcherStatus } from "../../../services/versionService";
import { colors } from "../../../styles/theme";

interface VersionPanelProps {
  photoId: number | null;
  photoFilename?: string;
  projectId: number | null;
  visible: boolean;
}

function VersionPanel({ photoId, photoFilename, projectId, visible }: VersionPanelProps) {
  const [versions, setVersions] = useState<PhotoVersion[]>([]);
  const [loading, setLoading] = useState(false);
  const [watcherStatus, setWatcherStatus] = useState<WatcherStatus>({
    running: false,
    dirs: [],
  });

  const loadVersions = useCallback(async () => {
    if (!photoId) {
      setVersions([]);
      return;
    }
    setLoading(true);
    try {
      const v = await versionService.getVersions(photoId);
      setVersions(v);
    } catch (err) {
      console.error("加载版本链失败:", err);
    } finally {
      setLoading(false);
    }
  }, [photoId]);

  const loadWatcherStatus = useCallback(async () => {
    try {
      const status = await versionService.getWatcherStatus();
      setWatcherStatus(status);
    } catch (err) {
      console.error("获取监听状态失败:", err);
    }
  }, []);

  useEffect(() => {
    if (visible) {
      loadVersions();
      loadWatcherStatus();
    }
  }, [visible, loadVersions, loadWatcherStatus]);

  // 监听版本关联事件
  useEffect(() => {
    if (!visible) return;

    let cancelled = false;
    const cleanupFns: Array<() => void> = [];

    versionService.onVersionLinked((event) => {
      if (photoId && event.original_id === photoId) {
        loadVersions();
      }
      message.success(`新版本已关联: ${event.version.file_name}`);
    }).then((fn) => {
      if (cancelled) fn();
      else cleanupFns.push(fn);
    });

    versionService.onWatcherStatus((status) => {
      setWatcherStatus(status);
    }).then((fn) => {
      if (cancelled) fn();
      else cleanupFns.push(fn);
    });

    return () => {
      cancelled = true;
      cleanupFns.forEach((fn) => fn());
    };
  }, [visible, photoId, loadVersions]);

  const handleToggleWatcher = async () => {
    try {
      if (watcherStatus.running) {
        await versionService.stopWatcher();
        message.info("已停止导出目录监听");
      } else {
        if (!projectId) {
          message.warning("请先打开项目");
          return;
        }
        const dirs = await versionService.startWatcher(projectId);
        message.success(`开始监听: ${dirs.join(", ")}`);
      }
      await loadWatcherStatus();
    } catch (err) {
      message.error(`操作失败: ${err}`);
    }
  };

  const handleLinkVersion = async () => {
    if (!photoId) return;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({
        multiple: false,
        title: "选择版本文件",
        filters: [{ name: "图片", extensions: ["jpg", "jpeg", "png", "tif", "tiff", "webp"] }],
      });
      if (!selected) return;

      await versionService.linkVersion(photoId, selected as string);
      message.success("版本关联成功");
      await loadVersions();
    } catch (err) {
      message.error(`关联失败: ${err}`);
    }
  };

  const handleUnlink = async (versionId: number) => {
    try {
      await versionService.unlinkVersion(versionId);
      message.success("已取消关联");
      await loadVersions();
    } catch (err) {
      message.error(`取消关联失败: ${err}`);
    }
  };

  const handleExport = async () => {
    if (!photoId) return;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择导出目录",
      });
      if (!selected) return;

      const exported = await versionService.exportFinal(photoId, selected as string);
      message.success(`已导出 ${exported.length} 个文件`);
    } catch (err) {
      message.error(`导出失败: ${err}`);
    }
  };

  if (!visible) return null;

  return (
    <div style={{ padding: "12px 16px", borderTop: `1px solid ${colors.border}`, background: "rgba(0,0,0,0.15)" }}>
      {/* 监听器状态 */}
      <div style={{ marginBottom: 12, display: "flex", alignItems: "center", gap: 8 }}>
        <Badge status={watcherStatus.running ? "processing" : "default"} />
        <span style={{ fontSize: 12, color: watcherStatus.running ? colors.success : colors.textSecondary }}>
          {watcherStatus.running
            ? `监听中: ${watcherStatus.dirs.join(", ")}`
            : "导出目录监听未启动"}
        </span>
        <Button
          size="small"
          type="text"
          icon={watcherStatus.running ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
          onClick={handleToggleWatcher}
        >
          {watcherStatus.running ? "停止" : "启动"}
        </Button>
      </div>

      {/* 版本链列表 */}
      {photoId ? (
        <>
          <div style={{ marginBottom: 8, display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 13, fontWeight: 500 }}>
              版本链 {photoFilename && `(${photoFilename})`}
            </span>
            <Space size={4}>
              <Button size="small" icon={<LinkOutlined />} onClick={handleLinkVersion}>
                关联
              </Button>
              <Button
                size="small"
                icon={<ExportOutlined />}
                onClick={handleExport}
                disabled={versions.length === 0}
                type="primary"
              >
                导出成品
              </Button>
            </Space>
          </div>

          {versions.length > 0 ? (
            <List
              size="small"
              loading={loading}
              dataSource={versions}
              renderItem={(v) => (
                <List.Item
                  style={{ padding: "4px 0" }}
                  actions={[
                    <Popconfirm
                      key="unlink"
                      title="确定取消关联？"
                      onConfirm={() => handleUnlink(v.id)}
                    >
                      <Button size="small" type="text" icon={<DisconnectOutlined />} danger />
                    </Popconfirm>,
                  ]}
                >
                  <List.Item.Meta
                    title={
                      <Space size={4}>
                        <Tag color="gold">V{v.version_number}</Tag>
                        <span style={{ fontSize: 12 }}>{v.file_name}</span>
                      </Space>
                    }
                    description={
                      <Space size={8} style={{ fontSize: 11, color: colors.textSecondary }}>
                        {v.source_app && <Tag color="purple">{v.source_app}</Tag>}
                        {v.file_size && <span>{formatFileSize(v.file_size)}</span>}
                        <span>{v.created_at}</span>
                      </Space>
                    }
                  />
                </List.Item>
              )}
            />
          ) : (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="暂无版本记录"
              style={{ margin: "16px 0" }}
            >
              <span style={{ fontSize: 12, color: colors.textSecondary }}>
                用外部软件处理后导出到项目导出目录，将自动关联
              </span>
            </Empty>
          )}
        </>
      ) : (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="请选择一张照片"
          style={{ margin: "16px 0" }}
        />
      )}
    </div>
  );
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default VersionPanel;
