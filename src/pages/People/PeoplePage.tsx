/**
 * 人物分类页面（Phase 3 实现）
 *
 * 展示人脸检测和人物分组结果
 * 当前为占位页面
 */

import { Card, Empty } from "antd";
import { colors, cardStyle as cardStyleBase } from "../../styles/theme";

function PeoplePage() {
  return (
    <Card title={<span style={{ color: colors.textPrimary }}>人物分类</span>} style={cardStyleBase}>
      <Empty description={<span style={{ color: colors.textMuted }}>人脸分类功能将在 Phase 3 实现</span>} />
    </Card>
  );
}

export default PeoplePage;
