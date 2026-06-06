import React, { forwardRef } from 'react';
import { Tag, Rate } from 'antd';
import { HeartFilled, VideoCameraOutlined } from '@ant-design/icons';
import { isVideo } from '../../../utils/media';
import type { Photo } from '../../../stores/photoStore';
import { colors } from '../../../styles/theme';
import { useGalleryStore } from '../../../stores/galleryStore';
import { groupPhotos } from '../../../stores/galleryStore';

interface Props {
  photos: Photo[];
  onPhotoClick: (photo: Photo, e: React.MouseEvent) => void;
}

export const MagazineLayout = React.memo(forwardRef<HTMLDivElement, Props>(({ photos, onPhotoClick }, ref) => {
  const groupBy = useGalleryStore((s) => s.groupBy === 'none' ? 'date' : s.groupBy);
  const grouped = groupPhotos(photos, groupBy);
  const entries = Array.from(grouped.entries()).filter(([k]) => k !== '');

  return (
    <div ref={ref} style={{ padding: '0 4px' }}>
      {entries.map(([key, group]) => {
        const hero = group[0];
        const rest = group.slice(1);
        return (
          <div key={key} style={{ marginBottom: 32 }}>
            {key && (
              <div style={{ fontSize: 13, fontWeight: 600, color: colors.textSecondary, marginBottom: 12, paddingLeft: 4 }}>
                {key}
              </div>
            )}
            <div
              data-photo-id={hero.id}
              onClick={(e) => onPhotoClick(hero, e)}
              style={{
                position: 'relative',
                borderRadius: 10,
                overflow: 'hidden',
                marginBottom: 8,
                cursor: 'pointer',
                height: 280,
                background: colors.bgThumbnail,
              }}
            >
              {isVideo(hero.file_type) ? (
                <div style={{ width: '100%', height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                  <VideoCameraOutlined style={{ fontSize: 48, color: '#9b8ec4' }} />
                </div>
              ) : (
                <img
                  src={hero.thumbnail_data || ''}
                  alt={hero.filename}
                  style={{ width: '100%', height: '100%', objectFit: 'cover' }}
                  loading="lazy"
                />
              )}
              <div style={{
                position: 'absolute',
                bottom: 0,
                left: 0,
                right: 0,
                padding: '40px 16px 12px',
                background: 'linear-gradient(to top, rgba(0,0,0,0.75) 0%, transparent 100%)',
              }}>
                <div style={{ fontSize: 16, fontWeight: 600, color: '#fff', marginBottom: 4 }}>
                  {hero.filename}
                </div>
                <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                  <Tag color={hero.file_type === 'raw' ? colors.statRaw : colors.statJpg} style={{ border: 'none', fontSize: 11 }}>{hero.file_type}</Tag>
                  {hero.camera_brand && <span style={{ fontSize: 12, color: 'rgba(255,255,255,0.7)' }}>{[hero.camera_brand, hero.camera_model].filter(Boolean).join(' ')}</span>}
                  {hero.rating > 0 && <Rate disabled value={hero.rating} style={{ fontSize: 11 }} />}
                  {hero.is_favorite && <HeartFilled style={{ color: colors.error, fontSize: 12 }} />}
                </div>
              </div>
            </div>
            {rest.length > 0 && (
              <div style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fill, minmax(120px, 1fr))',
                gap: 6,
              }}>
                {rest.map((p) => {
                  const src = p.thumbnail_data || '';
                  return (
                    <div
                      key={p.id}
                      data-photo-id={p.id}
                      onClick={(e) => onPhotoClick(p, e)}
                      style={{
                        position: 'relative',
                        aspectRatio: '1/1',
                        borderRadius: 6,
                        overflow: 'hidden',
                        cursor: 'pointer',
                        border: `1px solid ${colors.borderCard}`,
                        background: colors.bgThumbnail,
                      }}
                    >
                      {isVideo(p.file_type) ? (
                        <div style={{ width: '100%', height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                          <VideoCameraOutlined style={{ fontSize: 20, color: '#9b8ec4' }} />
                        </div>
                      ) : (
                        <img
                          src={src}
                          loading="lazy"
                          alt={p.filename}
                          style={{ width: '100%', height: '100%', objectFit: 'cover' }}
                        />
                      )}
                      {p.is_favorite && (
                        <HeartFilled style={{ position: 'absolute', top: 4, right: 4, fontSize: 10, color: colors.error }} />
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}));

MagazineLayout.displayName = 'MagazineLayout';
