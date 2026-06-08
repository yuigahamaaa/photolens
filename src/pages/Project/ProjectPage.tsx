import { useEffect, useState } from "react";
import { Card, Button, List, Empty, message, Input, Modal, Popconfirm, Spin } from "antd";
import { CameraOutlined, ClockCircleOutlined, SyncOutlined, DeleteOutlined, ScissorOutlined } from "@ant-design/icons";
import { projectService, ProjectInfo } from "../../services/projectService";
import { useAppStore } from "../../stores/appStore";
import { colors, cardStyle as cardStyleBase, openFolderCardStyle } from "../../styles/theme";
import { isPathSafe } from "../../utils/path";

function ProjectPage() {
  const setCurrentProject = useAppStore((s) => s.setCurrentProject);
  const [projects, setProjects] = useState<ProjectInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [nameModalOpen, setNameModalOpen] = useState(false);
  const [pendingFolder, setPendingFolder] = useState("");
  const [projectName, setProjectName] = useState("");
  const [scanning, setScanning] = useState(false);
  const [scanPhase, setScanPhase] = useState("");

  useEffect(() => { loadProjects(); }, []);

  const loadProjects = async () => {
    setLoading(true);
    try {
      const list = await projectService.listProjects();
      setProjects(list);
    } catch (err) {
      console.error("加载项目列表失败:", err);
    } finally {
      setLoading(false);
    }
  };

  const handleOpenFolder = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false, title: "选择项目文件夹" });
      if (selected) {
        const folderPath = selected as string;
        if (!isPathSafe(folderPath)) { message.warning("路径不安全"); return; }
        const folderName = folderPath.split(/[/\\]/).pop() || folderPath;
        setPendingFolder(folderPath);
        setProjectName(folderName);
        setNameModalOpen(true);
      }
    } catch { message.error("选择文件夹失败"); }
  };

  const handleConfirmOpen = async () => {
    if (!pendingFolder) return;
    setNameModalOpen(false);
    setScanning(true);
    setScanPhase("正在创建项目...");
    try {
      const project = await projectService.openProject(pendingFolder, projectName || undefined);
      setScanPhase("正在扫描照片...");
      const result = await projectService.scanProject(project.id);
      if (result.added > 0) message.success(`${result.added} 张照片已就绪`);
      setCurrentProject({ id: project.id, name: project.name, folderPath: project.folder_path });
    } catch (err: unknown) { message.error(`打开项目失败: ${String(err)}`);
    } finally { setScanning(false); setScanPhase(""); }
  };

  const handleOpenRecent = async (project: ProjectInfo) => {
    setScanning(true);
    setScanPhase("正在扫描照片...");
    try {
      const result = await projectService.scanProject(project.id);
      if (result.added > 0) message.info(`${result.added} 张新照片已就绪`);
      setCurrentProject({ id: project.id, name: project.name, folderPath: project.folder_path });
    } catch (err: unknown) { message.error(`打开项目失败: ${String(err)}`);
    } finally { setScanning(false); setScanPhase(""); }
  };

  const handleDeleteProject = async (project: ProjectInfo) => {
    try {
      await projectService.deleteProject(project.id);
      message.success(`项目 "${project.name}" 已删除`);
      loadProjects();
    } catch (err: unknown) { message.error(`删除失败: ${String(err)}`); }
  };

  if (scanning) {
    return (
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", height: "100%", background: colors.bgPage }}>
        <Spin size="large" />
        <p style={{ color: colors.textPrimary, marginTop: 24, fontSize: 15, fontWeight: 500 }}>{scanPhase}</p>
        <p style={{ color: colors.textMuted, marginTop: 8, fontSize: 12 }}>请勿关闭应用</p>
      </div>
    );
  }

  return (
    <div style={{ maxWidth: 580, margin: "80px auto", padding: "0 20px" }}>
      <div style={{ textAlign: "center", marginBottom: 48 }}>
        <div
          style={{
            fontSize: 36,
            color: colors.primary,
            marginBottom: 6,
            fontFamily: "'DM Mono', monospace",
            fontWeight: 500,
            letterSpacing: 4,
          }}
        >
          PHOTOLENS
        </div>
        <p style={{ color: colors.textTertiary, fontSize: 13, letterSpacing: 0.5 }}>
          摄影师的图片管理工具
        </p>
      </div>

      <div
        onClick={handleOpenFolder}
        style={{
          ...openFolderCardStyle,
          padding: "40px 20px",
          transition: "all 0.25s ease",
        }}
        onMouseEnter={(e) => {
          e.currentTarget.style.borderColor = "rgba(212, 168, 83, 0.4)";
          e.currentTarget.style.background = "rgba(212, 168, 83, 0.06)";
        }}
        onMouseLeave={(e) => {
          e.currentTarget.style.borderColor = "rgba(212, 168, 83, 0.25)";
          e.currentTarget.style.background = "rgba(212, 168, 83, 0.04)";
        }}
      >
        <CameraOutlined style={{ fontSize: 36, color: colors.primary, marginBottom: 14 }} />
        <p style={{ color: colors.textPrimary, fontSize: 15, fontWeight: 500, margin: 0 }}>
          打开文件夹作为项目
        </p>
        <p style={{ color: colors.textTertiary, fontSize: 12, marginTop: 6 }}>
          选择拍摄目录或任意包含照片的文件夹
        </p>
      </div>

      <Card style={{ ...cardStyleBase, borderRadius: 10, marginTop: 12 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
          <div>
            <div style={{ color: colors.textPrimary, fontSize: 13, fontWeight: 500, display: "flex", alignItems: "center", gap: 8 }}>
              <ScissorOutlined style={{ color: colors.primary }} />
              从分类结果创建项目
            </div>
            <div style={{ color: colors.textMuted, fontSize: 12, marginTop: 4 }}>
              先打开总文件夹并完成造型分类，再按组批量创建新项目。
            </div>
          </div>
          <Button type="default" onClick={handleOpenFolder}>
            打开总文件夹
          </Button>
        </div>
      </Card>

      <Card
        title={
          <span style={{ color: colors.textSecondary, fontSize: 13, fontWeight: 500 }}>
            <ClockCircleOutlined style={{ marginRight: 8, color: colors.textMuted }} />
            最近项目
          </span>
        }
        style={{ ...cardStyleBase, borderRadius: 10 }}
        extra={
          <Button
            type="text"
            icon={<SyncOutlined />}
            onClick={loadProjects}
            style={{ color: colors.textMuted }}
            size="small"
          />
        }
      >
        {projects.length === 0 ? (
          <Empty
            description={<span style={{ color: colors.textMuted, fontSize: 12 }}>暂无项目</span>}
            style={{ padding: 20 }}
          />
        ) : (
          <List
            dataSource={projects}
            loading={loading}
            renderItem={(item) => (
              <List.Item
                style={{
                  cursor: "pointer",
                  padding: "10px 12px",
                  borderRadius: 8,
                  marginBottom: 2,
                  transition: "all 0.2s",
                  border: "1px solid transparent",
                }}
                onClick={() => handleOpenRecent(item)}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = "rgba(255,255,255,0.02)";
                  e.currentTarget.style.borderColor = colors.border;
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = "transparent";
                  e.currentTarget.style.borderColor = "transparent";
                }}
                extra={
                  <Popconfirm
                    title="删除项目"
                    description="删除项目记录和缓存，源文件不会被删除。"
                    onConfirm={(e) => { e?.stopPropagation(); handleDeleteProject(item); }}
                    onCancel={(e) => e?.stopPropagation()}
                    okText="删除"
                    cancelText="取消"
                  >
                    <Button
                      type="text"
                      size="small"
                      icon={<DeleteOutlined style={{ color: colors.error }} />}
                      onClick={(e) => e.stopPropagation()}
                    />
                  </Popconfirm>
                }
              >
                <List.Item.Meta
                  title={<span style={{ color: colors.textPrimary, fontSize: 13 }}>{item.name}</span>}
                  description={
                    <span style={{ color: colors.textMuted, fontSize: 11, fontFamily: "'DM Mono', monospace" }}>
                      {item.folder_path} &middot; {item.photo_count} 张照片
                    </span>
                  }
                />
              </List.Item>
            )}
          />
        )}
      </Card>

      <Modal
        title="项目命名"
        open={nameModalOpen}
        onOk={handleConfirmOpen}
        onCancel={() => setNameModalOpen(false)}
        okText="打开"
        cancelText="取消"
      >
        <p style={{ color: colors.textTertiary, marginBottom: 10, fontSize: 12 }}>为项目取个名字</p>
        <Input
          value={projectName}
          onChange={(e) => setProjectName(e.target.value)}
          placeholder="如：20240101_漫展"
          size="large"
          onPressEnter={handleConfirmOpen}
        />
      </Modal>
    </div>
  );
}

export default ProjectPage;
