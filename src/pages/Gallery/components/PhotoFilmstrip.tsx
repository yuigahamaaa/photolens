import { memo, useRef, useEffect } from "react";
import { Photo } from "../../../stores/photoStore";
import { colors } from "../../../styles/theme";
import StarRating from "./StarRating";

interface PhotoFilmstripProps {
  photos: Photo[];
  previewIndex: number;
  onSelect: (index: number) => void;
  selectedIds: Set<number>;
  onToggleSelect: (id: number) => void;
}

function PhotoFilmstripInner({ photos, previewIndex, onSelect, selectedIds, onToggleSelect }: PhotoFilmstripProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const activeRef = useRef<HTMLDivElement>(null);

  // 自动滚动到当前预览项
  useEffect(() => {
    activeRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "center" });
  }, [previewIndex]);

  const handleClick = (index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      // Ctrl+点击：切换多选
      onToggleSelect(photos[index].id);
    } else if (e.shiftKey && photos.length > 0) {
      // Shift+点击：范围选择
      const start = Math.min(previewIndex, index);
      const end = Math.max(previewIndex, index);
      for (let i = start; i <= end; i++) {
        onToggleSelect(photos[i].id);
      }
    } else {
      // 普通点击：设为预览
      onSelect(index);
    }
  };

  return (
    <div
      ref={containerRef}
      style={{
        height: 120,
        display: "flex",
        overflowX: "auto",
        gap: 4,
        padding: "8px 12px",
        background: colors.bgContent,
        borderTop: `1px solid ${colors.border}`,
        flexShrink: 0,
      }}
    >
      {photos.map((photo, index) => {
        const isActive = index === previewIndex;
        const isSelected = selectedIds.has(photo.id);

        return (
          <div
            key={photo.id}
            ref={isActive ? activeRef : undefined}
            onClick={(e) => handleClick(index, e)}
            style={{
              position: "relative",
              width: 100,
              height: 100,
              flexShrink: 0,
              borderRadius: 4,
              overflow: "hidden",
              cursor: "pointer",
              border: isActive
                ? `2px solid ${colors.primary}`
                : isSelected
                ? `2px solid ${colors.primaryDefault}`
                : "2px solid transparent",
              transition: "border-color 0.15s",
            }}
          >
            {/* 缩略图 */}
            {photo.thumbnail_data ? (
              <img
                src={photo.thumbnail_data}
                alt={photo.filename}
                style={{ width: "100%", height: "100%", objectFit: "cover" }}
                loading="lazy"
              />
            ) : (
              <div style={{ width: "100%", height: "100%", background: colors.bgThumbnail }} />
            )}

            {/* 多选标记 */}
            {isSelected && (
              <div style={{
                position: "absolute", top: 2, left: 2,
                width: 16, height: 16, borderRadius: 3,
                background: colors.primaryDefault, display: "flex", alignItems: "center", justifyContent: "center",
                fontSize: 10, color: "#fff", fontWeight: "bold",
              }}>
                ✓
              </div>
            )}

            {/* 评分角标 */}
            {photo.rating > 0 && (
              <div style={{ position: "absolute", bottom: 2, left: 2, right: 2, display: "flex", justifyContent: "center" }}>
                <StarRating value={photo.rating} size="small" />
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

export default memo(PhotoFilmstripInner);
