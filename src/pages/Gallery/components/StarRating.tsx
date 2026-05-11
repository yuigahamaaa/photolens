import { memo, useState } from "react";
import { StarFilled, StarOutlined } from "@ant-design/icons";
import { colors } from "../../../styles/theme";

interface StarRatingProps {
  value: number;
  onChange?: (rating: number) => void;
  size?: "small" | "medium" | "large";
  allowClear?: boolean;
}

const SIZE_MAP = { small: 14, medium: 18, large: 24 };

function StarRatingInner({ value, onChange, size = "medium", allowClear = true }: StarRatingProps) {
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  const px = SIZE_MAP[size];
  const interactive = !!onChange;

  const handleClick = (star: number) => {
    if (!onChange) return;
    const newValue = allowClear && star === value ? 0 : star;
    console.log(`[StarRating] click star=${star} value=${value} allowClear=${allowClear} → newValue=${newValue}`);
    onChange(newValue);
  };

  return (
    <div
      style={{ display: "inline-flex", gap: 2, cursor: interactive ? "pointer" : "default" }}
      onMouseLeave={() => interactive && setHoverIndex(null)}
    >
      {[1, 2, 3, 4, 5].map((star) => {
        const filled = hoverIndex !== null ? star <= hoverIndex : star <= value;
        return (
          <span
            key={star}
            onMouseEnter={() => interactive && setHoverIndex(star)}
            onClick={() => handleClick(star)}
            style={{ fontSize: px, color: filled ? colors.primary : colors.textMuted, transition: "color 0.15s" }}
          >
            {filled ? <StarFilled /> : <StarOutlined />}
          </span>
        );
      })}
    </div>
  );
}

export default memo(StarRatingInner);
