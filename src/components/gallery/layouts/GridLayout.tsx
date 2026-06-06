import React, { forwardRef } from 'react';
import { PhotoCard } from '../PhotoCard';
import type { Photo } from '../../../stores/photoStore';

interface Props {
  photos: Photo[];
  onPhotoClick: (photo: Photo, e: React.MouseEvent) => void;
}

export const GridLayout = React.memo(forwardRef<HTMLDivElement, Props>(({ photos, onPhotoClick }, ref) => {
  return (
    <div
      ref={ref}
      style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))',
        gap: 8,
        padding: 4,
      }}
    >
      {photos.map((p) => (
        <PhotoCard
          key={p.id}
          photo={p}
          style="grid"
          onClick={(e) => onPhotoClick(p, e)}
          draggable
        />
      ))}
    </div>
  );
}));

GridLayout.displayName = 'GridLayout';
