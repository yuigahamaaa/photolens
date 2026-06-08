import { useMemo, useState } from "react";
import { Alert, Button, Modal, Radio, Space, Table, Typography, message } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppearanceGroup } from "../../../services/appearanceService";
import { projectService, SplitFileMode, SplitProjectsResult } from "../../../services/projectService";
import { isPathSafe } from "../../../utils/path";

interface Props {
  open: boolean;
  sourceProjectId: number;
  sourceProjectName: string;
  groups: AppearanceGroup[];
  selectedGroupIds: number[];
  onClose: () => void;
  onCompleted: (result: SplitProjectsResult) => void;
}

function safePreviewName(sourceProjectName: string, group: AppearanceGroup) {
  const label = group.name?.trim() || `造型组${group.id}`;
  return `${sourceProjectName}-${label}`.replace(/[\\/:*?"<>|]/g, "_").trim();
}

export default function AppearanceProjectSplitModal({
  open: visible,
  sourceProjectId,
  sourceProjectName,
  groups,
  selectedGroupIds,
  onClose,
  onCompleted,
}: Props) {
  const [outputRoot, setOutputRoot] = useState("");
  const [fileMode, setFileMode] = useState<SplitFileMode>("copy");
  const [submitting, setSubmitting] = useState(false);
  const selectedGroups = useMemo(
    () => groups.filter((group) => selectedGroupIds.includes(group.id)),
    [groups, selectedGroupIds]
  );

  const chooseOutputRoot = async () => {
    const selected = await open({ directory: true, multiple: false, title: "选择拆分项目目标目录" });
    if (typeof selected === "string") {
      if (!isPathSafe(selected)) {
        message.warning("路径不安全");
        return;
      }
      setOutputRoot(selected);
    }
  };

  const submit = async () => {
    if (!outputRoot) {
      message.warning("请选择目标目录");
      return;
    }
    if (fileMode === "move") {
      message.warning("移动模式将在后续阶段开放，当前请先使用复制模式");
      return;
    }
    setSubmitting(true);
    try {
      const result = await projectService.createProjectsFromAppearanceGroups({
        source_project_id: sourceProjectId,
        group_ids: selectedGroupIds,
        output_root: outputRoot,
        file_mode: fileMode,
        overwrite_existing: false,
      });
      onCompleted(result);
    } catch (err) {
      message.error(`创建项目失败: ${String(err)}`);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      title="按造型组创建项目"
      open={visible}
      width={780}
      onCancel={onClose}
      footer={[
        <Button key="cancel" onClick={onClose}>取消</Button>,
        <Button key="submit" type="primary" loading={submitting} disabled={selectedGroups.length === 0} onClick={submit}>
          创建项目
        </Button>,
      ]}
    >
      <Space direction="vertical" size={16} style={{ width: "100%" }}>
        <Alert
          type="info"
          showIcon
          message={`已选择 ${selectedGroups.length} 个造型组`}
          description="第一阶段默认使用复制模式，源项目文件不会被移动或删除。"
        />
        <Space>
          <Button onClick={chooseOutputRoot}>选择目标目录</Button>
          <Typography.Text copyable={!!outputRoot}>{outputRoot || "尚未选择目标目录"}</Typography.Text>
        </Space>
        <Radio.Group value={fileMode} onChange={(e) => setFileMode(e.target.value)}>
          <Radio.Button value="copy">复制</Radio.Button>
          <Radio.Button value="move" disabled>移动</Radio.Button>
          <Radio.Button value="project_only">仅创建项目</Radio.Button>
        </Radio.Group>
        <Table
          size="small"
          rowKey="id"
          pagination={false}
          dataSource={selectedGroups}
          columns={[
            { title: "造型组", dataIndex: "name", render: (name: string, group: AppearanceGroup) => name || `造型组 #${group.id}` },
            { title: "照片", dataIndex: "photo_count", width: 90 },
            { title: "新项目名", render: (_: unknown, group: AppearanceGroup) => safePreviewName(sourceProjectName, group) },
            { title: "目标目录", render: (_: unknown, group: AppearanceGroup) => outputRoot ? `${outputRoot}/${safePreviewName(sourceProjectName, group)}` : "选择目标目录后预览" },
          ]}
        />
      </Space>
    </Modal>
  );
}
