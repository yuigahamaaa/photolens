/**
 * 人物照片网格组件
 * 展示选中人物的所有照片，支持分页和右键菜单
 */

import { useState } from "react";
import { Pagination, Dropdown, Empty, Image } from "antd";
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
      {/* 照片数量信息 */}
      <div
        style={{
          color: colors.textSecondary,
          fontSize: 13,
          marginBottom: 12,
          padding: "0 4px",
        }}
      >
        共 {total} 张照片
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
        {photos.map((photo, index) => (
          <Dropdown
            key={photo.id}
            menu={handleContextMenu(photo)}
            trigger={["contextMenu"]}
          >
            <div
              onClick={() => {
                setPreviewIndex(index);
                setPreviewVisible(true);
              }}
              style={{
                position: "relative",
                aspectRatio: "1",
                borderRadius: 6,
                overflow: "hidden",
                cursor: "pointer",
                backgroundColor: colors.bgContent,
                border: `1px solid ${colors.border}`,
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
        ))}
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
