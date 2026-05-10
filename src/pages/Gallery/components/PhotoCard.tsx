import { memo } from "react";
import { Card, Tag, Popconfirm, Dropdown, message } from "antd";
import {
  PictureOutlined,
  DeleteOutlined,
  InfoCircleOutlined,
  ExportOutlined,
  EyeOutlined,
} from "@ant-design/icons";
import { Photo } from "../../../stores/photoStore";
import { InstalledAppInfo } from "../../../services/projectService";
import { projectService } from "../../../services/projectService";
import { colors, cardStyle } from "../../../styles/theme";
import { THUMBNAIL_CARD_HEIGHT } from "../../../constants";

interface PhotoCardProps {
  photo: Photo;
  installedApps: InstalledAppInfo[];
  onDoubleClick: (photo: Photo) => void;
  onViewDetail: (photo: Photo) => void;
  onDelete: (photo: Photo, deletePaired: boolean) => void;
  onOpenWith: (photo: Photo, appPath: string) => void;
}

function PhotoCardInner({
  photo,
  installedApps,
  onDoubleClick,
  onViewDetail,
  onDelete,
  onOpenWith,
}: PhotoCardProps) {
  const handleOpenWithSystem = async () => {
    try {
      await projectService.openWith(photo.filepath);
    } catch {
      message.error("打开失败");
    }
  };

  return (
    <Card
      hoverable
      style={{ ...cardStyle, borderRadius: 10, overflow: "hidden" }}
      cover={
        <div
          onDoubleClick={() => onDoubleClick(photo)}
          style={{
            height: THUMBNAIL_CARD_HEIGHT,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            background: colors.bgThumbnail,
            overflow: "hidden",
            cursor: "pointer",
          }}
          title="双击打开图片"
        >
          {photo.thumbnail_data ? (
            <img
              alt={photo.filename}
              src={photo.thumbnail_data}
              style={{ width: "100%", height: "100%", objectFit: "cover" }}
            />
          ) : (
            <PictureOutlined style={{ fontSize: 48, color: "#ccc" }} />
          )}
        </div>
      }
      size="small"
      actions={[
        <EyeOutlined key="open" onClick={handleOpenWithSystem} title="打开图片" />,
        <Dropdown
          key="openwith"
          menu={{
            items: [
              { key: "default", label: "系统默认查看器", onClick: () => onOpenWith(photo, "") },
              { type: "divider" },
              ...installedApps.map((app) => ({
                key: app.name,
                label: app.name,
                onClick: () => onOpenWith(photo, app.name),
              })),
              ...(installedApps.length === 0
                ? [{ key: "no-apps", label: "未找到图片编辑软件", disabled: true }]
                : []),
            ],
          }}
          trigger={["click"]}
        >
          <ExportOutlined title="用其他软件打开" />
        </Dropdown>,
        <InfoCircleOutlined key="info" onClick={() => onViewDetail(photo)} title="查看详情" />,
        <Popconfirm
          key="delete"
          title="删除照片"
          description={photo.paired_id ? "是否同时删除配对的 RAW/JPG？" : "确定删除此照片？"}
          onConfirm={() => onDelete(photo, !!photo.paired_id)}
          okText="删除"
          cancelText="取消"
        >
          <DeleteOutlined />
        </Popconfirm>,
      ]}
    >
      <Card.Meta
        title={
          <div
            style={{
              fontSize: 12,
              color: colors.textPrimary,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {photo.filename}
          </div>
        }
        description={
          <div style={{ fontSize: 11 }}>
            <Tag color={photo.file_type === "raw" ? "orange" : photo.file_type === "jpg" ? "blue" : "green"}>
              {photo.file_type.toUpperCase()}
            </Tag>
            {photo.camera_brand && <Tag color="default">{photo.camera_brand}</Tag>}
          </div>
        }
      />
    </Card>
  );
}

export default memo(PhotoCardInner);
