/**
 * 设置页面
 *
 * 职责：
 * 1. 主题切换（亮色/暗色/二次元）
 * 2. 壁纸设置
 * 3. 备份目录配置
 * 4. 人脸识别设置（Phase 3）
 * 5. 账号管理（Phase 6）
 */

import { useEffect, useState } from "react";
import { Card, Form, Select, Input, Button, Switch, Slider, message, Space, Tag, Modal } from "antd";
import { CheckCircleOutlined, ExclamationCircleOutlined } from "@ant-design/icons";
import { useAppStore } from "../../stores/appStore";
import { settingsService } from "../../services/settingsService";
import { faceService, type FaceSettings, type ModelStatus } from "../../services/faceService";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";

function SettingsPage() {
  const theme = useAppStore((state) => state.theme);
  const setTheme = useAppStore((state) => state.setTheme);
  const [backupRoot, setBackupRoot] = useState("");
  const [deletePaired, setDeletePaired] = useState(true);
  const [loading, setLoading] = useState(false);

  // 人脸识别设置
  const [faceSettings, setFaceSettings] = useState<FaceSettings>({ face_provider: "local", match_threshold: "0.65" });
  const [modelStatus, setModelStatus] = useState<ModelStatus | null>(null);
  const [faceLoading, setFaceLoading] = useState(false);
  const [matchThreshold, setMatchThreshold] = useState(0.65);

  // 加载设置
  useEffect(() => {
    loadSettings();
  }, []);

  const loadSettings = async () => {
    try {
      const settings = await settingsService.getSettings();
      setBackupRoot(settings.backup_root || "");
      setDeletePaired(settings.delete_paired !== "false");
    } catch (err) {
      console.error("加载设置失败:", err);
    }

    // 加载人脸识别设置
    try {
      const fs = await faceService.getFaceSettings();
      setFaceSettings(fs);
      setMatchThreshold(parseFloat(fs.match_threshold) || 0.65);
    } catch (err) {
      console.error("加载人脸设置失败:", err);
    }

    // 加载模型状态
    try {
      const status = await faceService.getModelStatus();
      setModelStatus(status);
    } catch (err) {
      console.error("加载模型状态失败:", err);
    }
  };

  // 切换主题
  const handleThemeChange = async (value: string) => {
    try {
      await settingsService.setTheme(value);
      setTheme(value as "light" | "dark" | "anime");
      message.success("主题已切换");
    } catch (err) {
      message.error("切换主题失败");
    }
  };

  // 切换配对删除
  const handleToggleDeletePaired = async (checked: boolean) => {
    setDeletePaired(checked);
    try {
      await settingsService.updateSetting("delete_paired", String(checked));
      message.success(checked ? "已开启配对删除" : "已关闭配对删除");
    } catch (err) {
      message.error("保存失败");
    }
  };

  // 保存备份目录
  const handleSaveBackupRoot = async () => {
    setLoading(true);
    try {
      await settingsService.updateSetting("backup_root", backupRoot);
      message.success("备份目录已保存");
    } catch (err) {
      message.error("保存失败");
    } finally {
      setLoading(false);
    }
  };

  // 更新人脸识别设置
  const handleUpdateFaceSettings = async (key: string, value: string) => {
    setFaceLoading(true);
    try {
      await faceService.updateFaceSettings({ [key]: value });
      setFaceSettings((prev) => ({ ...prev, [key]: value }));
      message.success("设置已保存");
    } catch (err) {
      message.error("保存失败");
    } finally {
      setFaceLoading(false);
    }
  };

  // 保存匹配阈值
  const handleSaveThreshold = async () => {
    setFaceLoading(true);
    try {
      await faceService.updateFaceSettings({ match_threshold: String(matchThreshold) });
      setFaceSettings((prev) => ({ ...prev, match_threshold: String(matchThreshold) }));
      message.success("阈值已保存");
    } catch (err) {
      message.error("保存失败");
    } finally {
      setFaceLoading(false);
    }
  };

  // 清除所有人脸数据
  const handleClearFaceData = async () => {
    Modal.confirm({
      title: "确认清除人脸数据",
      content: "此操作将清除所有已识别的人脸数据和人物分组。清除后可重新进行人脸分类，但之前的命名和分组信息将丢失。",
      okText: "确认清除",
      okType: "danger",
      cancelText: "取消",
      onOk: async () => {
        setFaceLoading(true);
        try {
          await faceService.clearAllFaceData();
          message.success("已清除所有人脸数据");
        } catch (err) {
          message.error("清除失败");
        } finally {
          setFaceLoading(false);
        }
      },
    });
  };

  const cardStyle = { ...cardStyleBase, marginBottom: 16 };

  return (
    <div>
      <Card title={<span style={{ color: colors.textPrimary }}>外观设置</span>} style={cardStyle}>
        <Form layout="vertical">
          <Form.Item label={<span style={{ color: colors.textLight }}>主题</span>}>
            <Select
              value={theme}
              onChange={handleThemeChange}
              options={[
                { label: "亮色模式", value: "light" },
                { label: "暗色模式", value: "dark" },
                { label: "二次元主题", value: "anime" },
              ]}
              style={{ width: 200 }}
            />
          </Form.Item>
        </Form>
      </Card>

      <Card title={<span style={{ color: colors.textPrimary }}>存储设置</span>} style={cardStyle}>
        <Form layout="vertical">
          <Form.Item label={<span style={{ color: colors.textLight }}>备份根目录</span>}>
            <Space>
              <Input
                value={backupRoot}
                onChange={(e) => setBackupRoot(e.target.value)}
                placeholder="留空使用默认路径 ~/.photolens/backup/"
                style={{ width: "100%", maxWidth: 400 }}
              />
              <Button type="primary" onClick={handleSaveBackupRoot} loading={loading}>
                保存
              </Button>
            </Space>
          </Form.Item>
        </Form>
      </Card>

      <Card title={<span style={{ color: colors.textPrimary }}>照片管理</span>} style={cardStyle}>
        <Form layout="vertical">
          <Form.Item label={<span style={{ color: colors.textLight }}>RAW/JPG 配对删除</span>}>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <Switch checked={deletePaired} onChange={handleToggleDeletePaired} />
              <span style={{ color: colors.textSecondary, fontSize: 13 }}>
                {deletePaired ? "删除 RAW 时同时删除配对的 JPG" : "RAW 和 JPG 独立删除"}
              </span>
            </div>
            <p style={{ color: colors.textMuted, fontSize: 12, marginTop: 8 }}>
              开启后，删除一张 RAW 文件时会同时删除同名的 JPG，反之亦然
            </p>
          </Form.Item>
        </Form>
      </Card>

      <Card title={<span style={{ color: colors.textPrimary }}>人脸识别</span>} style={cardStyle}>
        <Form layout="vertical">
          {/* 模型状态 */}
          <Form.Item label={<span style={{ color: colors.textLight }}>模型状态</span>}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              {modelStatus?.all_ready ? (
                <Tag icon={<CheckCircleOutlined />} color="success">
                  模型就绪
                </Tag>
              ) : modelStatus ? (
                <Tag icon={<ExclamationCircleOutlined />} color="warning">
                  缺少模型文件: {modelStatus.missing.join(", ")}
                </Tag>
              ) : (
                <Tag color="default">加载中...</Tag>
              )}
            </div>
          </Form.Item>

          {/* 识别引擎 */}
          <Form.Item label={<span style={{ color: colors.textLight }}>识别引擎</span>}>
            <Select
              value={faceSettings.face_provider}
              onChange={(v) => handleUpdateFaceSettings("face_provider", v)}
              style={{ width: 200 }}
              loading={faceLoading}
              options={[
                { label: "本地识别 (ONNX Runtime)", value: "local" },
                { label: "云端识别 (暂不可用)", value: "cloud", disabled: true },
              ]}
            />
            <p style={{ color: colors.textMuted, fontSize: 12, marginTop: 4 }}>
              本地识别使用 ONNX Runtime，支持 GPU/NPU 加速
            </p>
          </Form.Item>

          {/* 匹配阈值 */}
          <Form.Item label={<span style={{ color: colors.textLight }}>匹配阈值</span>}>
            <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
              <Slider
                min={0.4}
                max={0.9}
                step={0.05}
                value={matchThreshold}
                onChange={setMatchThreshold}
                onChangeComplete={handleSaveThreshold}
                style={{ flex: 1 }}
                tooltip={{ formatter: (v) => `相似度 ≥ ${(v! * 100).toFixed(0)}%` }}
              />
              <span style={{ color: colors.textSecondary, fontSize: 13, minWidth: 40 }}>
                {(matchThreshold * 100).toFixed(0)}%
              </span>
            </div>
            <p style={{ color: colors.textMuted, fontSize: 12, marginTop: 4 }}>
              阈值越高越严格（可能将同一人分为多人），阈值越低越宽松（可能将不同人合并）
            </p>
          </Form.Item>

          {/* 重新检测 */}
          <Form.Item label={<span style={{ color: colors.textLight }}>数据管理</span>}>
            <Space>
              <Button
                danger
                onClick={handleClearFaceData}
                loading={faceLoading}
              >
                清除所有人脸数据
              </Button>
              <span style={{ color: colors.textMuted, fontSize: 12 }}>
                清除后可重新进行人脸分类
              </span>
            </Space>
          </Form.Item>
        </Form>
      </Card>

      <Card title={<span style={{ color: colors.textPrimary }}>账号管理</span>} style={cardStyleBase}>
        <p style={{ color: colors.textMuted }}>账号系统将在 Phase 6 实现</p>
      </Card>
    </div>
  );
}

export default SettingsPage;
