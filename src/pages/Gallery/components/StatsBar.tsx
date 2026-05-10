import { Row, Col, Statistic } from "antd";
import { GalleryStats } from "../../../stores/photoStore";
import { colors, statCardStyle } from "../../../styles/theme";

interface StatsBarProps {
  stats: GalleryStats;
  compact?: boolean;
}

export default function StatsBar({ stats, compact = false }: StatsBarProps) {
  const items = [
    { label: "总计", value: stats.total, color: colors.primary, suffix: "张" },
    { label: "RAW", value: stats.raw_count, color: colors.statRaw, suffix: "张" },
    { label: "JPG", value: stats.jpg_count, color: colors.statJpg, suffix: "张" },
    { label: "已修图", value: stats.edited_count, color: colors.statEdited, suffix: "张" },
    { label: "已配对", value: stats.paired_count, color: colors.statPaired, suffix: "对" },
  ];

  if (compact) {
    return (
      <div style={{ display: "flex", alignItems: "center", gap: 12, fontSize: 12 }}>
        {items.map((item, i) => (
          <span key={item.label} style={{ color: colors.textSecondary }}>
            {i > 0 && <span style={{ margin: "0 4px", color: colors.border }}>|</span>}
            <span style={{ color: item.color, fontWeight: 600 }}>{item.value}</span>{" "}
            {item.label}
          </span>
        ))}
      </div>
    );
  }

  return (
    <Row gutter={16} style={{ marginBottom: 20 }}>
      {items.map((item) => (
        <Col span={4} key={item.label}>
          <div style={statCardStyle}>
            <Statistic
              title={<span style={{ color: colors.textSecondary, fontSize: 12 }}>{item.label}</span>}
              value={item.value}
              suffix={<span style={{ color: colors.textSecondary, fontSize: 12 }}>{item.suffix}</span>}
              valueStyle={{ color: item.color, fontSize: 28, fontWeight: 600 }}
            />
          </div>
        </Col>
      ))}
    </Row>
  );
}
