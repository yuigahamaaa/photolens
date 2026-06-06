import React from 'react';
import { Tooltip } from 'antd';
import { InfoCircleOutlined } from '@ant-design/icons';
import type { Photo } from '../../stores/photoStore';

interface Props {
  photo: Photo;
  children: React.ReactNode;
  visible?: boolean;
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

function formatDate(s?: string | null): string {
  if (!s) return '-';
  return s.replace('T', ' ').substring(0, 19);
}

export const PhotoInfoTooltip: React.FC<Props> = ({ photo, children, visible }) => {
  const content = (
    <div style={{ maxWidth: 280, fontSize: 12, lineHeight: '20px' }}>
      <div style={{ fontWeight: 600, marginBottom: 4, fontSize: 13 }}>{photo.filename}</div>
      <div style={{ display: 'grid', gridTemplateColumns: '70px 1fr', gap: '2px 8px' }}>
        <span style={{ color: 'rgba(255,255,255,0.55)' }}>类型</span>
        <span>{photo.file_type?.toUpperCase()}</span>
        <span style={{ color: 'rgba(255,255,255,0.55)' }}>大小</span>
        <span>{formatFileSize(photo.file_size)}</span>
        {(photo.width || photo.height) && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>尺寸</span>
            <span>{photo.width} × {photo.height}</span>
          </>
        )}
        {photo.camera_brand && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>相机</span>
            <span>{[photo.camera_brand, photo.camera_model].filter(Boolean).join(' ')}</span>
          </>
        )}
        {photo.lens_model && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>镜头</span>
            <span>{photo.lens_model}</span>
          </>
        )}
        {photo.iso != null && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>ISO</span>
            <span>{photo.iso}</span>
          </>
        )}
        {photo.aperture && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>光圈</span>
            <span>f/{photo.aperture}</span>
          </>
        )}
        {photo.shutter_speed && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>快门</span>
            <span>{photo.shutter_speed}s</span>
          </>
        )}
        {photo.focal_length && (
          <>
            <span style={{ color: 'rgba(255,255,255,0.55)' }}>焦距</span>
            <span>{photo.focal_length}mm</span>
          </>
        )}
        <span style={{ color: 'rgba(255,255,255,0.55)' }}>拍摄时间</span>
        <span>{formatDate(photo.shot_at)}</span>
        <span style={{ color: 'rgba(255,255,255,0.55)' }}>导入时间</span>
        <span>{formatDate(photo.created_at)}</span>
      </div>
    </div>
  );

  return (
    <Tooltip
      title={content}
      placement="right"
      overlayInnerStyle={{ background: 'rgba(0,0,0,0.88)', borderRadius: 8, padding: '10px 14px' }}
      mouseEnterDelay={0.4}
      destroyTooltipOnHide
    >
      {children}
    </Tooltip>
  );
};
