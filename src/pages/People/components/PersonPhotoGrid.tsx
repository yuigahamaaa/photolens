/**
 * 人物照片网格组件
 * 展示选中人物的所有照片，支持分页和右键菜单
 */

import { useState, useCallback } from "react";
import { Pagination, Dropdown, Empty, Image, Button } from "antd";
import {
  UserOutlined,
  StarFilled,
} from "@ant-design/icons";
import { colors } from "../../../styles/theme";
import type { PhotoSummary, PersonWithStats } from "../../../services/faceService";

interface PersonPhotoGridProps {
  person: PersonWithStats;
  photos: PhotoSummary[];
  total: number;
  page: number;
  onPageChange: (page: number) => void;
  onSetAvatar: (photoId: number) => void;
}

function PersonPhotoGrid({
  person: _person,
  photos,
  total,
  page,
  onPageChange,
  onSetAvatar,
}: PersonPhotoGridProps) {
  const [previewVisible, setPreviewVisible] = useState(false);
  const [previewIndex, setPreviewIndex] = useState(0);
  const [selectMode, setSelectMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());

  const toggleSelect = useCallback((id: number) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const selectAll = useCallback(() => {
    setSelectedIds(new Set(photos.map((p) => p.id)));
  }, [photos]);

  const clearSelection = useCallback(() => {
    setSelectedIds(new Set());
  }, []);

  const exitSelectMode = useCallback(() => {
    setSelectMode(false);
    setSelectedIds(new Set());
  }, []);

  const handleBatchSetAvatar = useCallback(() => {
    const first = selectedIds.values().next().value;
    if (first !== undefined) {
      onSetAvatar(first);
    }
    exitSelectMode();
  }, [selectedIds, onSetAvatar, exitSelectMode]);

  if (photos.length === 0 && total === 0) {
    return (
      <div
        style={{
          flex: 1,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <Empty
          description={
            <span style={{ color: colors.textMuted }}>
              该人物暂无照片
            </span>
          }
        />
      </div>
    );
  }

  const handleContextMenu = (photo: PhotoSummary) => ({
    items: [
      {
        key: "avatar",
        icon: <UserOutlined />,
        label: "设为头像",
        onClick: () => onSetAvatar(photo.id),
      },
    ],
  });

  return (
    <div style={{ flex: 1, display: "flex", flexDirection: "column" }}>
      {/* 顶部工具栏 */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          marginBottom: 12,
          padding: "0 4px",
        }}
      >
        {selectMode ? (
          <>
            <span style={{ color: colors.textSecondary, fontSize: 13 }}>
              已选 {selectedIds.size} 张
            </span>
            <div style={{ display: "flex", gap: 8 }}>
              <Button size="small" onClick={selectAll}>全选</Button>
              <Button size="small" onClick={clearSelection}>取消选择</Button>
              <Button
                size="small"
                type="primary"
                disabled={selectedIds.size === 0}
                onClick={handleBatchSetAvatar}
              >
                设为头像
              </Button>
              <Button size="small" onClick={exitSelectMode}>取消</Button>
            </div>
          </>
        ) : (
          <>
            <span style={{ color: colors.textSecondary, fontSize: 13 }}>
              共 {total} 张照片
            </span>
            <Button size="small" onClick={() => setSelectMode(true)}>选择</Button>
          </>
        )}
      </div>

      {/* 照片网格 */}
      <div
        style={{
          flex: 1,
          display: "grid",
          gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))",
          gap: 8,
          overflow: "auto",
          padding: "0 4px 16px",
        }}
      >
        {photos.map((photo, index) => {
          const isSelected = selectedIds.has(photo.id);
          return (
          <Dropdown
            key={photo.id}
            menu={handleContextMenu(photo)}
            trigger={["contextMenu"]}
          >
            <div
              onClick={() => {
                if (selectMode) {
                  toggleSelect(photo.id);
                } else {
                  setPreviewIndex(index);
                  setPreviewVisible(true);
                }
              }}
              style={{
                position: "relative",
                aspectRatio: "1",
                borderRadius: 6,
                overflow: "hidden",
                cursor: "pointer",
                backgroundColor: colors.bgContent,
                border: `1px solid ${selectMode && isSelected ? colors.primary : colors.border}`,
                transition: "transform 0.15s, box-shadow 0.15s",
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.transform = "scale(1.02)";
                e.currentTarget.style.boxShadow = `0 4px 12px rgba(0,0,0,0.3)`;
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.transform = "scale(1)";
                e.currentTarget.style.boxShadow = "none";
              }}
            >
              {selectMode && (
                <div
                  style={{
                    position: "absolute",
                    top: 6,
                    left: 6,
                    zIndex: 2,
                    width: 20,
                    height: 20,
                    borderRadius: "50%",
                    border: `2px solid ${isSelected ? colors.primary : "rgba(255,255,255,0.4)"}`,
                    background: isSelected ? colors.primary : "rgba(0,0,0,0.3)",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    transition: "all 0.15s",
                  }}
                >
                  {isSelected && (
                    <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
                      <path d="M2.5 6L5 8.5L9.5 3.5" stroke="#000" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
                    </svg>
                  )}
                </div>
              )}

              {photo.thumbnail_data ? (
                <img
                  src={photo.thumbnail_data}
                  alt={photo.filename}
                  style={{
                    width: "100%",
                    height: "100%",
                    objectFit: "cover",
                  }}
                  loading="lazy"
                />
              ) : (
                <div
                  style={{
                    width: "100%",
                    height: "100%",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    color: colors.textMuted,
                    fontSize: 12,
                  }}
                >
                  无缩略图
                </div>
              )}

              {/* 文件类型标签 */}
              <span
                style={{
                  position: "absolute",
                  top: 4,
                  left: 4,
                  padding: "1px 6px",
                  borderRadius: 3,
                  fontSize: 10,
                  fontWeight: 600,
                  backgroundColor:
                    photo.file_type === "raw"
                      ? "rgba(212,168,83,0.15)"
                      : photo.file_type === "edited"
                      ? "rgba(122,184,122,0.15)"
                      : "rgba(107,163,214,0.15)",
                  color:
                    photo.file_type === "raw"
                      ? colors.statRaw
                      : photo.file_type === "edited"
                      ? colors.statEdited
                      : colors.statJpg,
                  border: `1px solid ${
                    photo.file_type === "raw"
                      ? "rgba(212,168,83,0.25)"
                      : photo.file_type === "edited"
                      ? "rgba(122,184,122,0.25)"
                      : "rgba(107,163,214,0.25)"
                  }`,
                }}
              >
                {photo.file_type.toUpperCase()}
              </span>

              {/* 评分 */}
              {photo.rating > 0 && (
                <div
                  style={{
                    position: "absolute",
                    bottom: 4,
                    right: 4,
                    display: "flex",
                    gap: 1,
                  }}
                >
                  {Array.from({ length: photo.rating }).map((_, i) => (
                    <StarFilled
                      key={i}
                      style={{ fontSize: 10, color: colors.primary }}
                    />
                  ))}
                </div>
              )}
            </div>
          </Dropdown>
          );
        })}
      </div>

      {/* 分页 */}
      {total > 50 && (
        <div
          style={{
            display: "flex",
            justifyContent: "center",
            padding: "12px 0",
          }}
        >
          <Pagination
            current={page}
            total={total}
            pageSize={50}
            onChange={onPageChange}
            showSizeChanger={false}
            showQuickJumper
            size="small"
          />
        </div>
      )}

      {/* 图片预览 */}
      <Image.PreviewGroup
        preview={{
          visible: previewVisible,
          current: previewIndex,
          onVisibleChange: (vis) => setPreviewVisible(vis),
          onChange: (idx) => setPreviewIndex(idx),
        }}
      >
        {photos.map((photo) => (
          <Image
            key={photo.id}
            src={photo.thumbnail_data || undefined}
            style={{ display: "none" }}
          />
        ))}
      </Image.PreviewGroup>
    </div>
  );
}

export default PersonPhotoGrid;
