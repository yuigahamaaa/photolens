/**
 * 人物分类页面
 *
 * 功能：
 * 1. 触发式人脸分类（点击按钮执行）
 * 2. 人物列表展示（头像、名称、照片数量）
 * 3. 按人物浏览照片
 * 4. 人物管理（重命名、合并、删除）
 * 5. 实时进度显示
 */

import { useEffect, useCallback } from "react";
import { Card, Empty, message, Modal, Select } from "antd";
import {
  TeamOutlined,
  ExclamationCircleOutlined,
} from "@ant-design/icons";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";
import { useAppStore } from "../../stores/appStore";
import { useFaceStore, initFaceEventListeners } from "../../stores/faceStore";
import PersonCard from "./components/PersonCard";
import PersonPhotoGrid from "./components/PersonPhotoGrid";
import FaceScanButton from "./components/FaceScanButton";

function PeoplePage() {
  const currentProject = useAppStore((s) => s.currentProject);

  const {
    persons,
    selectedPersonId,
    personPhotos,
    personPhotoTotal,
    personPhotoPage,
    isProcessing,
    progress,
    processingStatus,
    loadPersons,
    selectPerson,
    loadPersonPhotos,
    startClassification,
    cancelClassification,
    loadProcessingStatus,
    renamePerson,
    mergePersons,
    deletePerson,
    setPersonAvatar,
  } = useFaceStore();

  // 初始化事件监听
  useEffect(() => {
    initFaceEventListeners();
  }, []);

  // 加载数据
  useEffect(() => {
    if (currentProject) {
      loadPersons();
      loadProcessingStatus(currentProject.id);
    }
  }, [currentProject]);

  // 监听分类完成事件
  useEffect(() => {
    const handler = (e: CustomEvent) => {
      const { success, message: msg } = e.detail;
      if (success) {
        message.success(msg);
        if (currentProject) {
          loadProcessingStatus(currentProject.id);
        }
      } else {
        message.error(msg);
      }
    };

    window.addEventListener("face-classification-done", handler as EventListener);
    return () =>
      window.removeEventListener("face-classification-done", handler as EventListener);
  }, [currentProject]);

  // 开始分类
  const handleStartClassification = useCallback(async () => {
    if (!currentProject) return;
    try {
      await startClassification(currentProject.id);
    } catch (err) {
      message.error(String(err));
    }
  }, [currentProject]);

  // 重命名人物
  const handleRename = useCallback(
    async (id: number, name: string) => {
      try {
        await renamePerson(id, name);
        message.success("重命名成功");
      } catch (err) {
        message.error("重命名失败");
      }
    },
    [renamePerson]
  );

  // 删除人物（带确认）
  const handleDelete = useCallback(
    (id: number) => {
      const person = persons.find((p) => p.id === id);
      if (!person) return;

      Modal.confirm({
        title: "删除人物",
        icon: <ExclamationCircleOutlined />,
        content: `确定要删除"${person.name}"吗？照片不会被删除，只是解除人物关联。`,
        okText: "删除",
        okType: "danger",
        cancelText: "取消",
        onOk: async () => {
          try {
            await deletePerson(id);
            message.success("已删除");
          } catch (err) {
            message.error("删除失败");
          }
        },
      });
    },
    [persons, deletePerson]
  );

  // 合并人物
  const handleMerge = useCallback(
    (fromId: number) => {
      const otherPersons = persons.filter((p) => p.id !== fromId);
      if (otherPersons.length === 0) {
        message.warning("没有其他人物可以合并");
        return;
      }

      let targetId: number | null = null;

      Modal.confirm({
        title: "合并人物",
        icon: <ExclamationCircleOutlined />,
        content: (
          <div>
            <p>选择要合并到的目标人物：</p>
            <Select
              style={{ width: "100%" }}
              placeholder="选择目标人物"
              onChange={(val) => {
                targetId = val;
              }}
              options={otherPersons.map((p) => ({
                label: `${p.name} (${p.photo_count} 张照片)`,
                value: p.id,
              }))}
            />
          </div>
        ),
        okText: "合并",
        cancelText: "取消",
        onOk: async () => {
          if (targetId === null) {
            message.warning("请选择目标人物");
            return;
          }
          try {
            await mergePersons(fromId, targetId);
            message.success("合并成功");
          } catch (err) {
            message.error("合并失败");
          }
        },
      });
    },
    [persons, mergePersons]
  );

  // 设置头像
  const handleSetAvatar = useCallback(
    async (photoId: number) => {
      if (!selectedPersonId) return;
      try {
        await setPersonAvatar(selectedPersonId, photoId);
        message.success("头像已更新");
      } catch (err) {
        message.error("设置头像失败");
      }
    },
    [selectedPersonId, setPersonAvatar]
  );

  // 翻页
  const handlePageChange = useCallback(
    (page: number) => {
      if (selectedPersonId) {
        loadPersonPhotos(selectedPersonId, page);
      }
    },
    [selectedPersonId, loadPersonPhotos]
  );

  // 当前选中的人物
  const selectedPerson = persons.find((p) => p.id === selectedPersonId);

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "calc(100vh - 120px)" }}>
      {/* 顶部工具栏 */}
      <Card
        style={{
          ...cardStyleBase,
          marginBottom: 12,
          flexShrink: 0,
        }}
        bodyStyle={{ padding: "12px 16px" }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 16,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <TeamOutlined style={{ color: colors.primary, fontSize: 18 }} />
            <span style={{ color: colors.textPrimary, fontWeight: 600, fontSize: 15 }}>
              人物分类
            </span>
            {processingStatus && (
              <span style={{ color: colors.textMuted, fontSize: 13 }}>
                {processingStatus.total_persons > 0
                  ? `${processingStatus.total_persons} 个人物 · ${processingStatus.total_faces} 张人脸`
                  : "尚未进行人脸分类"}
              </span>
            )}
          </div>

          <FaceScanButton
            isProcessing={isProcessing}
            progress={progress}
            onStart={handleStartClassification}
            onCancel={cancelClassification}
          />
        </div>
      </Card>

      {/* 主内容区 */}
      <div style={{ flex: 1, display: "flex", gap: 12, minHeight: 0 }}>
        {/* 左侧：人物列表 */}
        <Card
          style={{
            ...cardStyleBase,
            width: 260,
            flexShrink: 0,
            display: "flex",
            flexDirection: "column",
          }}
          bodyStyle={{
            flex: 1,
            overflow: "auto",
            padding: 8,
          }}
        >
          {persons.length === 0 ? (
            <div
              style={{
                height: "100%",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Empty
                description={
                  <span style={{ color: colors.textMuted, fontSize: 13 }}>
                    {isProcessing
                      ? "正在识别中..."
                      : "点击上方按钮开始人脸分类"}
                  </span>
                }
              />
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              {persons.map((person) => (
                <PersonCard
                  key={person.id}
                  person={person}
                  isSelected={person.id === selectedPersonId}
                  onSelect={selectPerson}
                  onRename={handleRename}
                  onDelete={handleDelete}
                  onMerge={handleMerge}
                />
              ))}
            </div>
          )}
        </Card>

        {/* 右侧：照片网格 */}
        <Card
          style={{
            ...cardStyleBase,
            flex: 1,
            display: "flex",
            flexDirection: "column",
          }}
          bodyStyle={{
            flex: 1,
            display: "flex",
            flexDirection: "column",
            overflow: "hidden",
            padding: 16,
          }}
        >
          {selectedPerson ? (
            <PersonPhotoGrid
              person={selectedPerson}
              photos={personPhotos}
              total={personPhotoTotal}
              page={personPhotoPage}
              onPageChange={handlePageChange}
              onSetAvatar={handleSetAvatar}
            />
          ) : (
            <div
              style={{
                flex: 1,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Empty
                description={
                  <span style={{ color: colors.textMuted }}>
                    {persons.length > 0
                      ? "选择左侧人物查看照片"
                      : "暂无人物数据"}
                  </span>
                }
              />
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}

export default PeoplePage;
