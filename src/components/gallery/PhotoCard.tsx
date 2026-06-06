import React from 'react';
import { Tag, Rate } from 'antd';
import {
  HeartFilled,
  VideoCameraOutlined,
} from '@ant-design/icons';
import { isVideo } from '../../utils/media';
import { useGalleryStore } from '../../stores/galleryStore';
import { PhotoInfoTooltip } from './PhotoInfoTooltip';
import type { Photo } from '../../stores/photoStore';
import { colors } from '../../styles/theme';

interface Props {
  photo: Photo;
  style?: 'grid' | 'list' | 'waterfall' | 'timeline' | 'magazine';
  onClick?: (e: React.MouseEvent) => void;
  draggable?: boolean;
}

const fileTypeColorMap: Record<string, string> = {
  raw: colors.statRaw,
  jpg: colors.statJpg,
  png: colors.statJpg,
  webp: colors.statJpg,
  gif: colors.statJpg,
  tiff: '#e8a065',
  edited: colors.statEdited,
};

export const PhotoCard: React.FC<Props> = ({ photo, style = 'grid', onClick, draggable }) => {
  const { selectedIds, showInfoTooltip } = useGalleryStore();
  const isSelected = selectedIds.has(photo.id);
  const isVideoFile = isVideo(photo.file_type);
  const src = photo.thumbnail_data || '';
  const ftColor = fileTypeColorMap[photo.file_type] || '#6b6760';

  const handleClick = (e: React.MouseEvent) => {
    onClick?.(e);
  };

  const handleDragStart = (e: React.DragEvent) => {
    e.dataTransfer.setData('application/photolens-photo', JSON.stringify({
      id: photo.id,
      filename: photo.filename,
      file_type: photo.file_type,
    }));
    e.dataTransfer.effectAllowed = 'copy';
  };

  const cardContent = (
    <div
      data-photo-id={photo.id}
      onClick={handleClick}
      draggable={draggable}
      onDragStart={handleDragStart}
      style={{
        position: 'relative',
        cursor: 'pointer',
        borderRadius: 6,
        overflow: 'hidden',
        border: isSelected
          ? `2px solid ${colors.primary}`
          : `1px solid ${colors.borderCard}`,
        background: colors.bgThumbnail,
        transition: 'border-color 0.2s, box-shadow 0.2s',
        ...(style === 'grid' ? { aspectRatio: '1/1' } : {}),
        ...(style === 'waterfall' ? { breakInside: 'avoid' } : {}),
      }}
    >
      {isVideoFile ? (
        <div style={{
          width: '100%',
          height: style === 'grid' ? '100%' : style === 'list' ? 60 : 180,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          background: colors.bgCard,
        }}>
          <VideoCameraOutlined style={{ fontSize: 28, color: '#9b8ec4' }} />
        </div>
      ) : (
        <img
          src={src}
          loading="lazy"
          alt={photo.filename}
          style={{
            width: '100%',
            height: style === 'grid' ? '100%' : style === 'list' ? 60 : 'auto',
            objectFit: 'cover',
            display: 'block',
            transition: 'transform 0.35s cubic-bezier(0.25, 0.46, 0.45, 0.94)',
          }}
          onMouseOver={(e) => { (e.target as HTMLImageElement).style.transform = 'scale(1.05)'; }}
          onMouseOut={(e) => { (e.target as HTMLImageElement).style.transform = ''; }}
        />
      )}

      {isSelected && (
        <div style={{
          position: 'absolute',
          inset: 0,
          background: 'rgba(212, 168, 83, 0.12)',
          pointerEvents: 'none',
        }} />
      )}

      <div style={{
        position: 'absolute',
        top: 6,
        left: 6,
        display: 'flex',
        gap: 4,
        alignItems: 'center',
      }}>
        <Tag
          color={ftColor}
          style={{
            fontSize: 10,
            lineHeight: '16px',
            padding: '0 5px',
            borderRadius: 3,
            textTransform: 'uppercase',
            margin: 0,
            border: 'none',
          }}
        >
          {photo.file_type}
        </Tag>
        {photo.is_favorite && (
          <HeartFilled style={{ fontSize: 11, color: colors.error, filter: 'drop-shadow(0 1px 2px rgba(0,0,0,0.5))' }} />
        )}
      </div>

      {photo.rating > 0 && (
        <div style={{
          position: 'absolute',
          bottom: 6,
          right: 6,
          display: 'flex',
          alignItems: 'center',
          gap: 3,
          background: 'rgba(0,0,0,0.6)',
          backdropFilter: 'blur(4px)',
          borderRadius: 4,
          padding: '2px 6px',
        }}>
          <Rate disabled value={photo.rating} style={{ fontSize: 10, lineHeight: 1 }} />
        </div>
      )}

      {style === 'grid' && (
        <div style={{
          position: 'absolute',
          bottom: 0,
          left: 0,
          right: 0,
          padding: '20px 8px 6px',
          background: 'linear-gradient(to top, rgba(0,0,0,0.65) 0%, transparent 100%)',
          fontSize: 11,
          color: 'rgba(255,255,255,0.75)',
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
        }}>
          {photo.filename}
        </div>
      )}
    </div>
  );

  if (showInfoTooltip) {
    return <PhotoInfoTooltip photo={photo}>{cardContent}</PhotoInfoTooltip>;
  }

  return cardContent;
};
