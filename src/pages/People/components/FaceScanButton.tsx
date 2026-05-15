/**
 * 人脸扫描按钮组件
 * 点击触发人脸分类，显示实时进度
 */

import { Button, Progress, Typography } from "antd";
import {
  ScanOutlined,
  LoadingOutlined,
  StopOutlined,
} from "@ant-design/icons";
import { colors } from "../../../styles/theme";

const { Text } = Typography;

interface FaceScanButtonProps {
  isProcessing: boolean;
  progress: {
    phase: string;
    current: number;
    total: number;
    current_file: string;
    percentage: number;
  } | null;
  onStart: () => void;
  onCancel: () => void;
}

function FaceScanButton({
  isProcessing,
  progress,
  onStart,
  onCancel,
}: FaceScanButtonProps) {
  if (isProcessing) {
    return (
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 12,
          padding: "8px 16px",
          backgroundColor: `${colors.primary}11`,
          borderRadius: 8,
          border: `1px solid ${colors.primary}33`,
        }}
      >
        <LoadingOutlined style={{ color: colors.primary, fontSize: 16 }} />

        <div style={{ flex: 1, minWidth: 200 }}>
          <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
            <Text style={{ color: colors.textPrimary, fontSize: 13 }}>
              {progress?.phase || "准备中..."}
            </Text>
            <Text style={{ color: colors.textSecondary, fontSize: 12 }}>
              {progress ? `${progress.current}/${progress.total}` : ""}
            </Text>
          </div>

          <Progress
            percent={progress?.percentage || 0}
            size="small"
            strokeColor={colors.primary}
            trailColor={colors.bgContent}
            showInfo={false}
            status="active"
          />

          {progress?.current_file && (
            <Text
              style={{
                color: colors.textMuted,
                fontSize: 11,
                display: "block",
                marginTop: 4,
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
              }}
            >
              {progress.current_file}
            </Text>
          )}
        </div>

        <Button
          size="small"
          icon={<StopOutlined />}
          onClick={onCancel}
          danger
        >
          取消
        </Button>
      </div>
    );
  }

  return (
    <Button
      type="primary"
      icon={<ScanOutlined />}
      onClick={onStart}
      style={{
        backgroundColor: colors.primary,
        borderColor: colors.primary,
      }}
    >
      开始人脸分类
    </Button>
  );
}

export default FaceScanButton;
