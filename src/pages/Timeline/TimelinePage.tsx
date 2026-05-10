/**
 * 时间线页面（Phase 4 实现）
 *
 * 按拍摄时间展示照片的时间线视图
 * 当前为占位页面
 */

import { Card, Empty } from "antd";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";

function TimelinePage() {
  return (
    <Card title={<span style={{ color: colors.textPrimary }}>时间线</span>} style={cardStyleBase}>
      <Empty description={<span style={{ color: colors.textMuted }}>时间线功能将在 Phase 4 实现</span>} />
    </Card>
  );
}

export default TimelinePage;
