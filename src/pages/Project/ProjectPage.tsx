/**
 * 项目选择页面
 *
 * 类似 VS Code 的启动界面：
 * - 打开文件夹（选择项目目录）
 * - 最近打开的项目列表
 *
 * 当没有打开项目时显示此页面
 */

import { useEffect, useState } from "react";
import { Card, Button, List, Empty, message, Input, Modal, Popconfirm, Spin, Progress } from "antd";
import { FolderOpenOutlined, ClockCircleOutlined, SyncOutlined, DeleteOutlined } from "@ant-design/icons";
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
  const [scanTotal, setScanTotal] = useState(0);
  const [scanPhase, setScanPhase] = useState("");

  useEffect(() => {
    loadProjects();
  }, []);

  /** 加载最近项目列表 */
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

  /** 选择文件夹打开项目 */
  const handleOpenFolder = async () => {
    // 使用 Tauri dialog 选择文件夹
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择项目文件夹",
      });

      if (selected) {
        const folderPath = selected as string;
        if (!isPathSafe(folderPath)) {
          message.warning("路径不安全");
          return;
        }
        // 弹出命名对话框
        const folderName = folderPath.split(/[/\\]/).pop() || folderPath;
        setPendingFolder(folderPath);
        setProjectName(folderName);
        setNameModalOpen(true);
      }
    } catch (err) {
      message.error("选择文件夹失败");
    }
  };

  /** 确认打开项目（扫描完成后进入图库） */
  const handleConfirmOpen = async () => {
    if (!pendingFolder) return;

    setNameModalOpen(false);
    setScanning(true);
    setScanPhase("正在创建项目...");

    try {
      const project = await projectService.openProject(pendingFolder, projectName || undefined);
      setScanPhase("正在扫描照片（并行处理中）...");

      const result = await projectService.scanProject(project.id);

      if (result.added > 0) {
        message.success(`${result.added} 张照片已就绪`);
      }

      setCurrentProject({
        id: project.id,
        name: project.name,
        folderPath: project.folder_path,
      });
    } catch (err: unknown) {
      message.error(`打开项目失败: ${String(err)}`);
    } finally {
      setScanning(false);
      setScanPhase("");
    }
  };

  /** 打开最近的项目（扫描完成后进入图库） */
  const handleOpenRecent = async (project: ProjectInfo) => {
    setScanning(true);
    setScanPhase("正在扫描照片（并行处理中）...");

    try {
      const result = await projectService.scanProject(project.id);

      if (result.added > 0) {
        message.info(`${result.added} 张新照片已就绪`);
      }

      setCurrentProject({
        id: project.id,
        name: project.name,
        folderPath: project.folder_path,
      });
    } catch (err: unknown) {
      message.error(`打开项目失败: ${String(err)}`);
    } finally {
      setScanning(false);
      setScanPhase("");
    }
  };

  /** 删除项目（不删除源文件） */
  const handleDeleteProject = async (project: ProjectInfo) => {
    try {
      await projectService.deleteProject(project.id);
      message.success(`项目 "${project.name}" 已删除（源文件未动）`);
      loadProjects();
    } catch (err: unknown) {
      message.error(`删除失败: ${String(err)}`);
    }
  };

  if (scanning) {
    return (
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", height: "100vh", background: colors.bgPage }}>
        <Spin size="large" />
        <p style={{ color: colors.textPrimary, marginTop: 24, fontSize: 16 }}>{scanPhase}</p>
        <p style={{ color: colors.textMuted, marginTop: 8, fontSize: 13 }}>请勿关闭应用，正在并行处理照片...</p>
      </div>
    );
  }

  return (
    <div style={{ maxWidth: 700, margin: "60px auto" }}>
      {/* 标题 */}
      <div style={{ textAlign: "center", marginBottom: 40 }}>
        <h1 style={{ color: colors.primary, fontSize: 32, marginBottom: 8 }}>PhotoLens</h1>
        <p style={{ color: colors.textTertiary, fontSize: 14 }}>选择文件夹打开项目，开始管理你的照片</p>
      </div>

      {/* 打开文件夹按钮 */}
      <Card
        hoverable
        style={openFolderCardStyle}
        onClick={handleOpenFolder}
      >
        <FolderOpenOutlined style={{ fontSize: 48, color: colors.primary, marginBottom: 12 }} />
        <p style={{ color: colors.textPrimary, fontSize: 16, margin: 0 }}>打开文件夹作为项目</p>
        <p style={{ color: colors.textTertiary, fontSize: 12, marginTop: 4 }}>
          选择今天拍摄的照片目录，或任意包含照片的文件夹
        </p>
      </Card>

      {/* 最近项目 */}
      <Card
          title={
            <span style={{ color: colors.textPrimary }}>
              <ClockCircleOutlined style={{ marginRight: 8 }} />
              最近项目
            </span>
          }
          style={{ ...cardStyleBase, borderRadius: 12 }}
          extra={
            <Button
              type="text"
              icon={<SyncOutlined />}
              onClick={loadProjects}
              style={{ color: colors.textTertiary }}
            />
          }
        >
          {projects.length === 0 ? (
            <Empty
              description={<span style={{ color: colors.textMuted }}>暂无项目，点击上方按钮打开文件夹</span>}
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
                    padding: "12px 16px",
                    borderRadius: 8,
                    marginBottom: 4,
                    transition: "background 0.2s",
                  }}
                  onClick={() => handleOpenRecent(item)}
                  onMouseEnter={(e) => (e.currentTarget.style.background = "rgba(255,255,255,0.04)")}
                  onMouseLeave={(e) => (e.currentTarget.style.background = "transparent")}
                  extra={
                    <Popconfirm
                      title="删除项目"
                      description="删除项目记录和缓存，源文件不会被删除。确定吗？"
                      onConfirm={(e) => { e?.stopPropagation(); handleDeleteProject(item); }}
                      onCancel={(e) => e?.stopPropagation()}
                      okText="删除"
                      cancelText="取消"
                    >
                      <Button
                        type="text"
                        size="small"
                        icon={<DeleteOutlined style={{ color: "#ff4d4f" }} />}
                        onClick={(e) => e.stopPropagation()}
                      />
                    </Popconfirm>
                  }
                >
                  <List.Item.Meta
                    title={<span style={{ color: colors.textPrimary }}>{item.name}</span>}
                    description={
                      <span style={{ color: colors.textMuted, fontSize: 12 }}>
                        {item.folder_path} · {item.photo_count} 张照片
                      </span>
                    }
                  />
                </List.Item>
              )}
            />
          )}
        </Card>

      {/* 项目命名对话框 */}
      <Modal
        title="项目命名"
        open={nameModalOpen}
        onOk={handleConfirmOpen}
        onCancel={() => setNameModalOpen(false)}
        okText="打开"
        cancelText="取消"
      >
        <p style={{ color: colors.textTertiary, marginBottom: 8 }}>为项目取个名字（或使用文件夹名）</p>
        <Input
          value={projectName}
          onChange={(e) => setProjectName(e.target.value)}
          placeholder="如：20240101_漫展_Cos角色名"
          size="large"
          onPressEnter={handleConfirmOpen}
        />
      </Modal>
    </div>
  );
}

export default ProjectPage;
