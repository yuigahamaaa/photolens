import { useEffect, useCallback, useState } from "react";
import { Card, Empty, Image, message, Modal, Pagination, Select, Segmented, Button, Checkbox } from "antd";
import {
  TeamOutlined,
  ExclamationCircleOutlined,
  ScanOutlined,
  LoadingOutlined,
  SkinOutlined,
  PictureOutlined,
  StarFilled,
  PlusOutlined,
} from "@ant-design/icons";
import { getColors, cardStyle as cardStyleBase } from "../../styles/theme";
import { useAppStore } from "../../stores/appStore";
import { useFaceStore, initFaceEventListeners } from "../../stores/faceStore";
import { useAppearanceStore, initAppearanceEventListeners } from "../../stores/appearanceStore";
import PersonCard from "./components/PersonCard";
import PersonPhotoGrid from "./components/PersonPhotoGrid";
import AppearanceProjectSplitModal from "./components/AppearanceProjectSplitModal";

type TabKey = "appearance" | "face";

function PeoplePage() {
  const currentProject = useAppStore((s) => s.currentProject);
  const [activeTab, setActiveTab] = useState<TabKey>("appearance");
  const [splitModalOpen, setSplitModalOpen] = useState(false);
  const colors = getColors(useAppStore((s) => s.theme));

  const ap = useAppearanceStore();
  const face = useFaceStore();

  useEffect(() => {
    initAppearanceEventListeners();
    initFaceEventListeners();
  }, []);

  useEffect(() => {
    if (currentProject) {
      ap.loadGroups(currentProject.id);
      ap.loadStatus(currentProject.id);
      face.loadPersons(currentProject.id);
      face.loadProcessingStatus(currentProject.id);
    }
  }, [currentProject]);

  useEffect(() => {
    const handler = (e: CustomEvent) => {
      const { success, message: msg } = e.detail;
      if (success) { message.success(msg); currentProject && ap.loadStatus(currentProject.id); }
      else message.error(msg);
    };
    window.addEventListener("appearance-classification-done", handler as EventListener);
    return () => window.removeEventListener("appearance-classification-done", handler as EventListener);
  }, [currentProject]);

  useEffect(() => {
    const handler = (e: CustomEvent) => {
      const { success, message: msg } = e.detail;
      if (success) { message.success(msg); currentProject && face.loadProcessingStatus(currentProject.id); }
      else message.error(msg);
    };
    window.addEventListener("face-classification-done", handler as EventListener);
    return () => window.removeEventListener("face-classification-done", handler as EventListener);
  }, [currentProject]);

  const handleStart = useCallback(async () => {
    if (!currentProject) return;
    try {
      if (activeTab === "appearance") await ap.startClassification(currentProject.id);
      else await face.startClassification(currentProject.id);
    } catch (err) { message.error(String(err)); }
  }, [currentProject, activeTab]);

  const handleRenameGroup = useCallback((id: number) => {
    const group = ap.groups.find((g) => g.id === id);
    if (!group) return;
    let name = group.name || `造型组 ${group.id}`;
    Modal.confirm({
      title: "重命名造型组",
      content: <input id="rn-input" defaultValue={name} style={{ width: "100%", padding: "8px", borderRadius: 6, border: `1px solid ${colors.border}`, background: colors.bgContent, color: colors.textPrimary }} autoFocus />,
      onOk: async () => {
        const input = document.getElementById("rn-input") as HTMLInputElement;
        if (input?.value) { try { await ap.renameGroup(id, input.value); message.success("已重命名"); } catch { message.error("重命名失败"); } }
      },
    });
  }, [ap, colors]);

  const handleDeleteGroup = useCallback((id: number) => {
    Modal.confirm({
      title: "删除造型组", icon: <ExclamationCircleOutlined />,
      content: "确定要删除这个造型组吗？照片不会被删除。",
      okText: "删除", okType: "danger", cancelText: "取消",
      onOk: async () => { try { await ap.deleteGroup(id); message.success("已删除"); } catch { message.error("删除失败"); } },
    });
  }, [ap]);

  const handleRenamePerson = useCallback(async (id: number, name: string) => {
    try { await face.renamePerson(id, name); message.success("重命名成功"); } catch { message.error("重命名失败"); }
  }, [face]);

  const handleDeletePerson = useCallback((id: number) => {
    const person = face.persons.find((p) => p.id === id);
    if (!person) return;
    Modal.confirm({
      title: "删除人物", icon: <ExclamationCircleOutlined />,
      content: `确定要删除"${person.name}"吗？照片不会被删除。`,
      okText: "删除", okType: "danger", cancelText: "取消",
      onOk: async () => { try { await face.deletePerson(id); message.success("已删除"); } catch { message.error("删除失败"); } },
    });
  }, [face]);

  const handleMergePerson = useCallback((fromId: number) => {
    const others = face.persons.filter((p) => p.id !== fromId);
    if (!others.length) { message.warning("没有其他人物可以合并"); return; }
    let targetId: number | null = null;
    Modal.confirm({
      title: "合并人物", icon: <ExclamationCircleOutlined />,
      content: <div><p>选择目标人物：</p><Select style={{ width: "100%" }} placeholder="选择目标" onChange={(v) => { targetId = v; }} options={others.map((p) => ({ label: `${p.name} (${p.photo_count} 张)`, value: p.id }))} /></div>,
      okText: "合并", cancelText: "取消",
      onOk: async () => { if (targetId === null) { message.warning("请选择目标"); return; } try { await face.mergePersons(fromId, targetId); message.success("合并成功"); } catch { message.error("合并失败"); } },
    });
  }, [face]);

  const isProcessing = activeTab === "appearance" ? ap.isProcessing : face.isProcessing;
  const progress = activeTab === "appearance" ? ap.progress : face.progress;

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "calc(100vh - 120px)" }}>
      <Card style={{ ...cardStyleBase, marginBottom: 12, flexShrink: 0 }} bodyStyle={{ padding: "12px 16px" }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <TeamOutlined style={{ color: colors.primary, fontSize: 18 }} />
            <Segmented
              value={activeTab}
              onChange={(v) => setActiveTab(v as TabKey)}
              options={[
                { label: <span style={{ display: "flex", alignItems: "center", gap: 6 }}><SkinOutlined /> 造型组</span>, value: "appearance" },
                { label: <span style={{ display: "flex", alignItems: "center", gap: 6 }}><PictureOutlined /> 人脸分类</span>, value: "face" },
              ]}
            />
            <span style={{ color: colors.textMuted, fontSize: 13 }}>
              {activeTab === "appearance"
                ? ap.status ? (ap.status.total_groups > 0 ? `${ap.status.total_groups} 个造型组 · ${ap.status.single_photos} 张单人照` : "尚未进行造型分类") : ""
                : face.processingStatus ? (face.processingStatus.total_persons > 0 ? `${face.processingStatus.total_persons} 个人物 · ${face.processingStatus.total_faces} 张人脸` : "尚未进行人脸分类") : ""}
            </span>
          </div>
          {isProcessing ? (
            <div style={{ display: "flex", alignItems: "center", gap: 12, padding: "8px 16px", backgroundColor: `${colors.primary}11`, borderRadius: 8, border: `1px solid ${colors.primary}33` }}>
              <LoadingOutlined style={{ color: colors.primary, fontSize: 16 }} />
              <span style={{ color: colors.textPrimary, fontSize: 13 }}>{progress?.phase || "准备中..."} {progress ? `${progress.current}/${progress.total}` : ""}</span>
              <span style={{ fontSize: 12, color: colors.textSecondary }}>{progress ? `${Math.round(progress.percentage)}%` : ""}</span>
              <span style={{ cursor: "pointer", color: colors.error, marginLeft: 8 }} onClick={activeTab === "appearance" ? ap.cancelClassification : face.cancelClassification}>取消</span>
            </div>
          ) : (
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <span style={{ cursor: "pointer", color: colors.primary, display: "flex", alignItems: "center", gap: 6 }} onClick={handleStart}>
                <ScanOutlined /> {activeTab === "appearance" ? "开始造型分类" : "开始人脸分类"}
              </span>
              {activeTab === "appearance" && ap.groups.length > 0 && (
                <Button
                  size="small"
                  icon={<PlusOutlined />}
                  disabled={ap.selectedGroupIdsForSplit.length === 0}
                  onClick={() => setSplitModalOpen(true)}
                >
                  创建项目{ap.selectedGroupIdsForSplit.length > 0 ? ` (${ap.selectedGroupIdsForSplit.length})` : ""}
                </Button>
              )}
            </div>
          )}
        </div>
      </Card>

      <div style={{ flex: 1, display: "flex", gap: 12, minHeight: 0 }}>
        <Card style={{ ...cardStyleBase, width: 260, flexShrink: 0, display: "flex", flexDirection: "column" }} bodyStyle={{ flex: 1, overflow: "auto", padding: 8 }}>
          {activeTab === "appearance" ? (
            ap.groups.length === 0 ? (
              <div style={{ height: "100%", display: "flex", alignItems: "center", justifyContent: "center" }}>
                <Empty description={<span style={{ color: colors.textMuted, fontSize: 13 }}>{ap.isProcessing ? "正在分析造型..." : "点击上方按钮开始造型分类"}</span>} />
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                {ap.groups.map((g) => (
                  <div key={g.id} onClick={() => ap.selectGroup(g.id)}
                    style={{ display: "flex", alignItems: "center", gap: 10, padding: "8px 10px", borderRadius: 8, cursor: "pointer",
                      background: g.id === ap.selectedGroupId ? colors.primaryMuted : "transparent",
                      border: g.id === ap.selectedGroupId ? `1px solid ${colors.primary}33` : "1px solid transparent", transition: "all 0.15s" }}>
                    <Checkbox
                      checked={ap.selectedGroupIdsForSplit.includes(g.id)}
                      onClick={(e) => e.stopPropagation()}
                      onChange={() => ap.toggleGroupForSplit(g.id)}
                    />
                    <div style={{ width: 40, height: 40, borderRadius: 8, background: colors.bgContent, display: "flex", alignItems: "center", justifyContent: "center" }}>
                      <SkinOutlined style={{ color: colors.primary, fontSize: 18 }} />
                    </div>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ color: colors.textPrimary, fontSize: 13, fontWeight: 500, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{g.name || `造型组 #${g.id}`}</div>
                      <div style={{ color: colors.textMuted, fontSize: 11, marginTop: 2 }}>{g.photo_count} 张照片</div>
                    </div>
                    <div style={{ display: "flex", gap: 4 }}>
                      <span style={{ fontSize: 11, color: colors.textMuted, cursor: "pointer" }} onClick={(e) => { e.stopPropagation(); handleRenameGroup(g.id); }}>命名</span>
                      <span style={{ fontSize: 11, color: colors.error, cursor: "pointer" }} onClick={(e) => { e.stopPropagation(); handleDeleteGroup(g.id); }}>删除</span>
                    </div>
                  </div>
                ))}
              </div>
            )
          ) : (
            face.persons.length === 0 ? (
              <div style={{ height: "100%", display: "flex", alignItems: "center", justifyContent: "center" }}>
                <Empty description={<span style={{ color: colors.textMuted, fontSize: 13 }}>{face.isProcessing ? "正在识别中..." : "点击上方按钮开始人脸分类"}</span>} />
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                {face.persons.map((p) => (
                  <PersonCard key={p.id} person={p} isSelected={p.id === face.selectedPersonId}
                    onSelect={face.selectPerson} onRename={handleRenamePerson} onDelete={handleDeletePerson} onMerge={handleMergePerson} />
                ))}
              </div>
            )
          )}
        </Card>

        <Card style={{ ...cardStyleBase, flex: 1, display: "flex", flexDirection: "column" }} bodyStyle={{ flex: 1, display: "flex", flexDirection: "column", overflow: "hidden", padding: 16 }}>
          {activeTab === "appearance" ? (
            ap.selectedGroupId && ap.groups.find((g) => g.id === ap.selectedGroupId) ? (
              <div style={{ flex: 1, display: "flex", flexDirection: "column" }}>
                <div style={{ marginBottom: 12 }}>
                  <span style={{ color: colors.textPrimary, fontWeight: 600, fontSize: 15 }}>
                    {ap.groups.find((g) => g.id === ap.selectedGroupId)?.name || `造型组 #${ap.selectedGroupId}`}
                  </span>
                  <span style={{ color: colors.textMuted, fontSize: 13, marginLeft: 8 }}>
                    {ap.groupPhotoTotal} 张照片
                  </span>
                </div>
                <div style={{ flex: 1, overflow: "auto" }}>
                  {ap.groupPhotos.length > 0 ? (
                    <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(160px, 1fr))", gap: 8 }}>
                      <Image.PreviewGroup>
                        {ap.groupPhotos.map((photo) => (
                          <div
                            key={photo.id}
                            style={{
                              position: "relative",
                              aspectRatio: "1",
                              background: colors.bgThumbnail,
                              borderRadius: 8,
                              overflow: "hidden",
                              border: `1px solid ${colors.border}`,
                            }}
                          >
                            {photo.thumbnail_data ? (
                              <Image
                                src={photo.thumbnail_data}
                                alt={photo.filename}
                                preview={{ src: photo.thumbnail_data }}
                                style={{ width: "100%", height: "100%", objectFit: "cover" }}
                              />
                            ) : (
                              <div style={{ width: "100%", height: "100%", display: "flex", alignItems: "center", justifyContent: "center" }}>
                                <span style={{ color: colors.textMuted, fontSize: 12 }}>无缩略图</span>
                              </div>
                            )}
                            <span
                              style={{
                                position: "absolute",
                                top: 4,
                                left: 4,
                                padding: "1px 6px",
                                borderRadius: 3,
                                fontSize: 10,
                                fontWeight: 600,
                                backgroundColor: "rgba(0,0,0,0.45)",
                                color: colors.textPrimary,
                              }}
                            >
                              {photo.file_type.toUpperCase()}
                            </span>
                            {photo.rating > 0 && (
                              <div style={{ position: "absolute", bottom: 4, right: 4, display: "flex", gap: 1 }}>
                                {Array.from({ length: photo.rating }).map((_, i) => (
                                  <StarFilled key={i} style={{ fontSize: 10, color: colors.primary }} />
                                ))}
                              </div>
                            )}
                          </div>
                        ))}
                      </Image.PreviewGroup>
                    </div>
                  ) : <Empty description={<span style={{ color: colors.textMuted }}>暂无照片</span>} />}
                </div>
                {ap.groupPhotoTotal > 50 && (
                  <div style={{ display: "flex", justifyContent: "center", paddingTop: 12 }}>
                    <Pagination
                      current={ap.groupPhotoPage}
                      total={ap.groupPhotoTotal}
                      pageSize={50}
                      showSizeChanger={false}
                      showQuickJumper
                      size="small"
                      onChange={(page) => {
                        if (ap.selectedGroupId) ap.loadGroupPhotos(ap.selectedGroupId, page);
                      }}
                    />
                  </div>
                )}
              </div>
            ) : (
              <div style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center" }}>
                <Empty description={<span style={{ color: colors.textMuted }}>{ap.groups.length > 0 ? "选择左侧造型组查看照片" : "暂无造型组数据"}</span>} />
              </div>
            )
          ) : face.selectedPersonId && face.persons.find((p) => p.id === face.selectedPersonId) ? (
            <PersonPhotoGrid person={face.persons.find((p) => p.id === face.selectedPersonId)!} photos={face.personPhotos} total={face.personPhotoTotal} page={face.personPhotoPage}
              onPageChange={(page) => { if (face.selectedPersonId && currentProject) face.loadPersonPhotos(face.selectedPersonId, currentProject.id, page); }}
              onSetAvatar={async (photoId) => { if (face.selectedPersonId) { try { await face.setPersonAvatar(face.selectedPersonId, photoId); message.success("头像已更新"); } catch { message.error("设置失败"); } } }} />
          ) : (
            <div style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center" }}>
              <Empty description={<span style={{ color: colors.textMuted }}>{face.persons.length > 0 ? "选择左侧人物查看照片" : "暂无人物数据"}</span>} />
            </div>
          )}
        </Card>
      </div>
      {currentProject && (
        <AppearanceProjectSplitModal
          open={splitModalOpen}
          sourceProjectId={currentProject.id}
          sourceProjectName={currentProject.name}
          groups={ap.groups}
          selectedGroupIds={ap.selectedGroupIdsForSplit}
          onClose={() => setSplitModalOpen(false)}
          onCompleted={(result) => {
            setSplitModalOpen(false);
            ap.clearGroupSplitSelection();
            message.success(`已创建 ${result.created_projects.length} 个项目，复制 ${result.copied_files} 个文件`);
          }}
        />
      )}
    </div>
  );
}

export default PeoplePage;
