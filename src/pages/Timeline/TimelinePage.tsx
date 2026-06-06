/**
 * 时间线页面（Phase 4 实现）
 *
 * 按拍摄时间展示照片的时间线视图
 * 当前为占位页面
 */

import { Card, Tag } from "antd";
import { ClockCircleOutlined } from "@ant-design/icons";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";

function TimelinePage() {
  return (
    <Card title={<span style={{ color: colors.textPrimary }}>时间线</span>} style={cardStyleBase}>
      <div style={{ textAlign: "center", padding: "60px 0" }}>
        <ClockCircleOutlined style={{ fontSize: 48, color: colors.textMuted, marginBottom: 16 }} />
        <h3 style={{ color: colors.textSecondary, fontSize: 18, marginBottom: 8 }}>按时间线浏览照片</h3>
        <p style={{ color: colors.textMuted, fontSize: 14, marginBottom: 16 }}>
          按拍摄日期自动分组 · 日/月/年视图切换 · 快速定位特定时段的照片
        </p>
        <Tag color="default">预计 Phase 4 上线</Tag>
      </div>
    </Card>
  );
}

export default TimelinePage;
