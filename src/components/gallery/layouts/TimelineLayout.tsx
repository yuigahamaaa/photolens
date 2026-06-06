import React, { forwardRef } from 'react';
import { Tag } from 'antd';
import { ClockCircleOutlined } from '@ant-design/icons';
import { PhotoCard } from '../PhotoCard';
import type { Photo } from '../../../stores/photoStore';
import { colors } from '../../../styles/theme';
import { useGalleryStore } from '../../../stores/galleryStore';
import { groupPhotos } from '../../../stores/galleryStore';

interface Props {
  photos: Photo[];
  onPhotoClick: (photo: Photo, e: React.MouseEvent) => void;
}

function formatDateLabel(key: string, groupBy: string): string {
  if (!key) return '全部';
  if (groupBy === 'date') {
    const d = new Date(key);
    return d.toLocaleDateString('zh-CN', { year: 'numeric', month: 'long', day: 'numeric' });
  }
  if (groupBy === 'month') {
    const [y, m] = key.split('-');
    return `${y}年${parseInt(m)}月`;
  }
  if (groupBy === 'year') return `${key}年`;
  return key;
}

export const TimelineLayout = React.memo(forwardRef<HTMLDivElement, Props>(({ photos, onPhotoClick }, ref) => {
  const groupBy = useGalleryStore((s) => s.groupBy === 'none' ? 'date' : s.groupBy);
  const grouped = groupPhotos(photos, groupBy);
  const entries = Array.from(grouped.entries()).filter(([k]) => k !== '');

  return (
    <div ref={ref} style={{ padding: '0 4px' }}>
      {entries.map(([key, group]) => (
        <div key={key} style={{ marginBottom: 24 }}>
          <div style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            marginBottom: 10,
            paddingLeft: 8,
          }}>
            <div style={{
              width: 10,
              height: 10,
              borderRadius: '50%',
              background: colors.primary,
              boxShadow: `0 0 6px ${colors.primary}40`,
              flexShrink: 0,
            }} />
            <span style={{ fontSize: 14, fontWeight: 600, color: colors.textPrimary }}>
              {formatDateLabel(key, groupBy)}
            </span>
            <Tag color="rgba(255,255,255,0.08)" style={{ color: colors.textTertiary, fontSize: 11, border: 'none' }}>
              {group.length} 张
            </Tag>
          </div>
          <div style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fill, minmax(140px, 1fr))',
            gap: 6,
            marginLeft: 15,
            paddingLeft: 10,
            borderLeft: `2px solid ${colors.border}`,
          }}>
            {group.map((p) => (
              <PhotoCard
                key={p.id}
                photo={p}
                style="grid"
                onClick={(e) => onPhotoClick(p, e)}
                draggable
              />
            ))}
          </div>
        </div>
      ))}
      {entries.length === 0 && photos.length > 0 && (
        <div style={{ textAlign: 'center', padding: 40, color: colors.textMuted }}>
          暂无时间线分组数据
        </div>
      )}
    </div>
  );
}));

TimelineLayout.displayName = 'TimelineLayout';
