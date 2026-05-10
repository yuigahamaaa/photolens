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
import { Card, Form, Select, Input, Button, Switch, message, Space } from "antd";
import { useAppStore } from "../../stores/appStore";
import { settingsService } from "../../services/settingsService";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";

function SettingsPage() {
  const theme = useAppStore((state) => state.theme);
  const setTheme = useAppStore((state) => state.setTheme);
  const [backupRoot, setBackupRoot] = useState("");
  const [deletePaired, setDeletePaired] = useState(true);
  const [loading, setLoading] = useState(false);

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
                style={{ width: 400 }}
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
        <p style={{ color: colors.textMuted }}>人脸识别功能将在 Phase 3 实现</p>
      </Card>

      <Card title={<span style={{ color: colors.textPrimary }}>账号管理</span>} style={cardStyleBase}>
        <p style={{ color: colors.textMuted }}>账号系统将在 Phase 6 实现</p>
      </Card>
    </div>
  );
}

export default SettingsPage;
