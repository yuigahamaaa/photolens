import React, { forwardRef } from 'react';
import { Tag, Rate } from 'antd';
import {
  HeartFilled,
  VideoCameraOutlined,
} from '@ant-design/icons';
import { isVideo, formatFileSize } from '../../../utils/media';
import { colors } from '../../../styles/theme';
import type { Photo } from '../../../stores/photoStore';

interface Props {
  photos: Photo[];
  onPhotoClick: (photo: Photo, e: React.MouseEvent) => void;
}

export const ListLayout = React.memo(forwardRef<HTMLDivElement, Props>(({ photos, onPhotoClick }, ref) => {
  return (
    <div ref={ref} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
      {photos.map((p) => {
        const src = p.thumbnail_data || '';
        const isVid = isVideo(p.file_type);
        return (
          <div
            key={p.id}
            data-photo-id={p.id}
            onClick={(e) => onPhotoClick(p, e)}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              padding: '6px 12px',
              borderRadius: 6,
              cursor: 'pointer',
              transition: 'background 0.15s',
              borderBottom: `1px solid ${colors.border}`,
            }}
            onMouseEnter={(e) => { (e.currentTarget as HTMLDivElement).style.background = 'rgba(255,255,255,0.03)'; }}
            onMouseLeave={(e) => { (e.currentTarget as HTMLDivElement).style.background = ''; }}
          >
            <div style={{ width: 48, height: 48, borderRadius: 4, overflow: 'hidden', flexShrink: 0, background: colors.bgCard }}>
              {isVid ? (
                <div style={{ width: '100%', height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                  <VideoCameraOutlined style={{ fontSize: 18, color: '#9b8ec4' }} />
                </div>
              ) : (
                <img src={src} loading="lazy" alt="" style={{ width: '100%', height: '100%', objectFit: 'cover' }} />
              )}
            </div>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: 13, color: colors.textPrimary, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {p.filename}
              </div>
              <div style={{ fontSize: 11, color: colors.textTertiary, marginTop: 2, display: 'flex', gap: 8, alignItems: 'center' }}>
                <Tag color={p.file_type === 'raw' ? colors.statRaw : colors.statJpg} style={{ fontSize: 9, lineHeight: '14px', padding: '0 4px', border: 'none', margin: 0 }}>{p.file_type}</Tag>
                <span>{formatFileSize(p.file_size)}</span>
                {p.width && p.height && <span>{p.width}×{p.height}</span>}
              </div>
            </div>
            <div style={{ fontSize: 11, color: colors.textTertiary, flexShrink: 0, width: 160, textAlign: 'right' }}>
              {[p.camera_brand, p.camera_model].filter(Boolean).join(' ') || ''}
            </div>
            <div style={{ flexShrink: 0, width: 90, textAlign: 'center' }}>
              {p.rating > 0 ? <Rate disabled value={p.rating} style={{ fontSize: 10 }} /> : <span style={{ color: colors.textMuted, fontSize: 11 }}>—</span>}
            </div>
            <div style={{ flexShrink: 0, width: 32, textAlign: 'center' }}>
              {p.is_favorite && <HeartFilled style={{ color: colors.error, fontSize: 12 }} />}
            </div>
            <div style={{ fontSize: 11, color: colors.textTertiary, flexShrink: 0, width: 140, textAlign: 'right' }}>
              {(p.shot_at || p.created_at || '').replace('T', ' ').substring(0, 16)}
            </div>
          </div>
        );
      })}
    </div>
  );
}));

ListLayout.displayName = 'ListLayout';
