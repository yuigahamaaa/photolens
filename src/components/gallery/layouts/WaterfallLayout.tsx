import React, { forwardRef } from 'react';
import { PhotoCard } from '../PhotoCard';
import type { Photo } from '../../../stores/photoStore';

interface Props {
  photos: Photo[];
  onPhotoClick: (photo: Photo, e: React.MouseEvent) => void;
  columns?: number;
}

export const WaterfallLayout = React.memo(forwardRef<HTMLDivElement, Props>(({ photos, onPhotoClick, columns = 4 }, ref) => {
  const colArrays: Photo[][] = Array.from({ length: columns }, () => []);
  photos.forEach((p, i) => {
    colArrays[i % columns].push(p);
  });

  return (
    <div
      ref={ref}
      style={{
        display: 'flex',
        gap: 8,
        padding: 4,
      }}
    >
      {colArrays.map((col, ci) => (
        <div key={ci} style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
          {col.map((p) => (
            <PhotoCard
              key={p.id}
              photo={p}
              style="waterfall"
              onClick={(e) => onPhotoClick(p, e)}
              draggable
            />
          ))}
        </div>
      ))}
    </div>
  );
}));

WaterfallLayout.displayName = 'WaterfallLayout';
