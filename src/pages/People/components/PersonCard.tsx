/**
 * 人物卡片组件
 * 展示人物头像、名称、照片数量，支持选中、重命名、删除
 */

import { useState, useRef, useEffect } from "react";
import { Avatar, Badge, Dropdown, Input } from "antd";
import {
  UserOutlined,
  EditOutlined,
  DeleteOutlined,
  MergeCellsOutlined,
} from "@ant-design/icons";
import { colors } from "../../../styles/theme";
import type { PersonWithStats } from "../../../services/faceService";

interface PersonCardProps {
  person: PersonWithStats;
  isSelected: boolean;
  onSelect: (id: number) => void;
  onRename: (id: number, name: string) => void;
  onDelete: (id: number) => void;
  onMerge: (id: number) => void;
}

function PersonCard({
  person,
  isSelected,
  onSelect,
  onRename,
  onDelete,
  onMerge,
}: PersonCardProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [editName, setEditName] = useState(person.name);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (isEditing && inputRef.current) {
      inputRef.current.focus();
      inputRef.current.select();
    }
  }, [isEditing]);

  const handleDoubleClick = () => {
    setIsEditing(true);
    setEditName(person.name);
  };

  const handleSaveName = () => {
    const trimmed = editName.trim();
    if (trimmed && trimmed !== person.name) {
      onRename(person.id, trimmed);
    }
    setIsEditing(false);
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") {
      handleSaveName();
    } else if (e.key === "Escape") {
      setIsEditing(false);
      setEditName(person.name);
    }
  };

  const menuItems = [
    {
      key: "rename",
      icon: <EditOutlined />,
      label: "重命名",
      onClick: () => {
        setIsEditing(true);
        setEditName(person.name);
      },
    },
    {
      key: "merge",
      icon: <MergeCellsOutlined />,
      label: "合并到...",
      onClick: () => onMerge(person.id),
    },
    {
      type: "divider" as const,
    },
    {
      key: "delete",
      icon: <DeleteOutlined />,
      label: "删除人物",
      danger: true,
      onClick: () => onDelete(person.id),
    },
  ];

  const avatarContent = person.avatar_thumbnail ? (
    <img
      src={person.avatar_thumbnail}
      alt={person.name}
      style={{ width: "100%", height: "100%", objectFit: "cover" }}
    />
  ) : (
    <UserOutlined style={{ fontSize: 24 }} />
  );

  return (
    <Dropdown menu={{ items: menuItems }} trigger={["contextMenu"]}>
      <div
        onClick={() => onSelect(person.id)}
        onDoubleClick={handleDoubleClick}
        style={{
          display: "flex",
          alignItems: "center",
          gap: 12,
          padding: "10px 12px",
          cursor: "pointer",
          borderRadius: 8,
          backgroundColor: isSelected
            ? `${colors.primary}22`
            : "transparent",
          border: isSelected
            ? `1px solid ${colors.primary}44`
            : "1px solid transparent",
          transition: "all 0.2s",
        }}
        onMouseEnter={(e) => {
          if (!isSelected) {
            e.currentTarget.style.backgroundColor = `${colors.bgContent}88`;
          }
        }}
        onMouseLeave={(e) => {
          if (!isSelected) {
            e.currentTarget.style.backgroundColor = "transparent";
          }
        }}
      >
        <Badge count={person.face_count} size="small" offset={[-4, 36]}>
          <Avatar
            size={44}
            icon={<UserOutlined />}
            src={person.avatar_thumbnail}
            style={{
              backgroundColor: isSelected ? colors.primary : colors.bgCard,
              flexShrink: 0,
            }}
          >
            {avatarContent}
          </Avatar>
        </Badge>

        <div style={{ flex: 1, minWidth: 0 }}>
          {isEditing ? (
            <Input
              ref={inputRef as any}
              value={editName}
              onChange={(e) => setEditName(e.target.value)}
              onBlur={handleSaveName}
              onKeyDown={handleKeyDown}
              size="small"
              style={{
                backgroundColor: colors.bgContent,
                color: colors.textPrimary,
                border: `1px solid ${colors.primary}`,
              }}
            />
          ) : (
            <div
              style={{
                color: colors.textPrimary,
                fontWeight: isSelected ? 600 : 400,
                fontSize: 14,
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
              }}
            >
              {person.name}
            </div>
          )}
          <div
            style={{
              color: colors.textMuted,
              fontSize: 12,
              marginTop: 2,
            }}
          >
            {person.photo_count} 张照片
          </div>
        </div>
      </div>
    </Dropdown>
  );
}

export default PersonCard;
