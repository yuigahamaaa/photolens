import React, { useCallback } from 'react';
import { Button, Space, Tag, message, Popconfirm } from 'antd';
import {
  DeleteOutlined,
  HeartFilled,
  CloseCircleOutlined,
  CheckSquareOutlined,
} from '@ant-design/icons';
import { useGalleryStore } from '../../stores/galleryStore';
import { photoService } from '../../services/photoService';
import { colors } from '../../styles/theme';

interface Props {
  totalCount: number;
  allPhotoIds: number[];
  onRefresh: () => void;
}

export const BatchOperationBar: React.FC<Props> = ({ totalCount, allPhotoIds, onRefresh }) => {
  const { selectedIds, clearSelection, selectAll } = useGalleryStore();
  const count = selectedIds.size;

  const handleSelectAll = useCallback(() => {
    selectAll(allPhotoIds);
  }, [allPhotoIds, selectAll]);

  const handleBatchDelete = useCallback(async () => {
    try {
      for (const id of selectedIds) {
        await photoService.deletePhoto(id, false, false);
      }
      message.success(`已删除 ${count} 张照片`);
      clearSelection();
      onRefresh();
    } catch {
      message.error('批量删除失败');
    }
  }, [selectedIds, count, clearSelection, onRefresh]);

  const handleBatchRate = useCallback(async (rating: number) => {
    try {
      await photoService.updateRatingBatch(Array.from(selectedIds), rating);
      message.success(`已为 ${count} 张照片设置 ${rating} 星`);
      clearSelection();
      onRefresh();
    } catch {
      message.error('批量评分失败');
    }
  }, [selectedIds, count, clearSelection, onRefresh]);

  if (count === 0) return null;

  return (
    <div
      style={{
        position: 'fixed',
        bottom: 20,
        left: '50%',
        transform: 'translateX(-50%)',
        zIndex: 100,
        display: 'flex',
        alignItems: 'center',
        gap: 12,
        padding: '10px 20px',
        background: 'rgba(22, 22, 25, 0.95)',
        backdropFilter: 'blur(12px)',
        border: `1px solid ${colors.borderCard}`,
        borderRadius: 12,
        boxShadow: '0 8px 32px rgba(0, 0, 0, 0.5)',
      }}
    >
      <Tag
        color={colors.primary}
        style={{
          fontSize: 13,
          fontWeight: 600,
          lineHeight: '22px',
          padding: '0 8px',
          borderRadius: 6,
          border: 'none',
        }}
      >
        已选 {count} 张
      </Tag>
      <Space size={4}>
        <Button size="small" icon={<CheckSquareOutlined />} onClick={handleSelectAll}>
          全选
        </Button>
        <Button size="small" icon={<CloseCircleOutlined />} onClick={clearSelection}>
          取消
        </Button>
      </Space>
      <div style={{ width: 1, height: 20, background: colors.border }} />
      <Space size={4}>
        {[1, 2, 3, 4, 5].map((n) => (
          <Button key={n} size="small" onClick={() => handleBatchRate(n)}>
            {n}★
          </Button>
        ))}
      </Space>
      <div style={{ width: 1, height: 20, background: colors.border }} />
      <Popconfirm
        title={`确定删除这 ${count} 张照片？`}
        onConfirm={handleBatchDelete}
        okText="删除"
        cancelText="取消"
        okButtonProps={{ danger: true }}
      >
        <Button size="small" icon={<DeleteOutlined />} danger>
          删除
        </Button>
      </Popconfirm>
    </div>
  );
};
