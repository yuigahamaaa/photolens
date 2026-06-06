import { create } from 'zustand';
import type { Photo } from './photoStore';

export type LayoutMode = 'grid' | 'list' | 'waterfall' | 'timeline' | 'magazine';
export type SortBy = 'shot_at' | 'created_at' | 'file_size' | 'filename' | 'rating';
export type SortOrder = 'asc' | 'desc';
export type GroupBy = 'none' | 'date' | 'month' | 'year' | 'camera';

export interface GalleryFilters {
  file_type: string | null;
  min_rating: number;
  max_rating: number;
  camera_brand: string | null;
  camera_model: string | null;
  date_from: string | null;
  date_to: string | null;
  keyword: string;
  is_favorite: boolean | null;
  is_deleted: boolean;
}

export interface GalleryState {
  layout: LayoutMode;
  filters: GalleryFilters;
  selectedIds: Set<number>;
  lastClickedId: number | null;
  sortBy: SortBy;
  sortOrder: SortOrder;
  groupBy: GroupBy;
  showInfoTooltip: boolean;

  setLayout: (layout: LayoutMode) => void;
  setFilters: (filters: Partial<GalleryFilters>) => void;
  resetFilters: () => void;
  toggleSelect: (id: number) => void;
  selectRange: (ids: number[]) => void;
  selectAll: (ids: number[]) => void;
  clearSelection: () => void;
  setSelectedIds: (ids: Set<number>) => void;
  setLastClickedId: (id: number | null) => void;
  setSortBy: (sortBy: SortBy) => void;
  setSortOrder: (order: SortOrder) => void;
  toggleSortOrder: () => void;
  setGroupBy: (groupBy: GroupBy) => void;
  setShowInfoTooltip: (show: boolean) => void;
}

const defaultFilters: GalleryFilters = {
  file_type: null,
  min_rating: 0,
  max_rating: 5,
  camera_brand: null,
  camera_model: null,
  date_from: null,
  date_to: null,
  keyword: '',
  is_favorite: null,
  is_deleted: false,
};

export const useGalleryStore = create<GalleryState>((set) => ({
  layout: 'grid',
  filters: { ...defaultFilters },
  selectedIds: new Set(),
  lastClickedId: null,
  sortBy: 'shot_at',
  sortOrder: 'desc',
  groupBy: 'none',
  showInfoTooltip: true,

  setLayout: (layout) => set({ layout }),

  setFilters: (partial) =>
    set((state) => ({
      filters: { ...state.filters, ...partial },
    })),

  resetFilters: () => set({ filters: { ...defaultFilters } }),

  toggleSelect: (id) =>
    set((state) => {
      const next = new Set(state.selectedIds);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return { selectedIds: next, lastClickedId: id };
    }),

  selectRange: (ids) =>
    set((state) => {
      const next = new Set(state.selectedIds);
      ids.forEach((id) => next.add(id));
      return { selectedIds: next };
    }),

  selectAll: (ids) => set({ selectedIds: new Set(ids) }),

  clearSelection: () => set({ selectedIds: new Set(), lastClickedId: null }),

  setSelectedIds: (ids) => set({ selectedIds: ids }),

  setLastClickedId: (id) => set({ lastClickedId: id }),

  setSortBy: (sortBy) => set({ sortBy }),

  setSortOrder: (order) => set({ sortOrder: order }),

  toggleSortOrder: () =>
    set((state) => ({
      sortOrder: state.sortOrder === 'asc' ? 'desc' : 'asc',
    })),

  setGroupBy: (groupBy) => set({ groupBy }),

  setShowInfoTooltip: (show) => set({ showInfoTooltip: show }),
}));

export function filterPhotos(photos: Photo[], filters: GalleryFilters): Photo[] {
  return photos.filter((p) => {
    if (filters.file_type && p.file_type !== filters.file_type) return false;
    if (p.rating < filters.min_rating) return false;
    if (p.rating > filters.max_rating) return false;
    if (filters.camera_brand && p.camera_brand !== filters.camera_brand) return false;
    if (filters.camera_model && p.camera_model !== filters.camera_model) return false;
    if (filters.is_favorite !== null && p.is_favorite !== filters.is_favorite) return false;
    if (filters.is_deleted !== p.is_deleted) return false;
    if (filters.date_from) {
      const d = p.shot_at || p.created_at;
      if (d && d < filters.date_from) return false;
    }
    if (filters.date_to) {
      const d = p.shot_at || p.created_at;
      if (d && d > filters.date_to) return false;
    }
    if (filters.keyword) {
      const kw = filters.keyword.toLowerCase();
      const match =
        p.filename.toLowerCase().includes(kw) ||
        p.camera_brand?.toLowerCase().includes(kw) ||
        p.camera_model?.toLowerCase().includes(kw) ||
        p.lens_model?.toLowerCase().includes(kw);
      if (!match) return false;
    }
    return true;
  });
}

export function sortPhotos(photos: Photo[], sortBy: SortBy, sortOrder: SortOrder): Photo[] {
  const sorted = [...photos].sort((a, b) => {
    let va: string | number | null = a[sortBy as keyof Photo] as any;
    let vb: string | number | null = b[sortBy as keyof Photo] as any;
    if (va == null) va = '';
    if (vb == null) vb = '';
    if (typeof va === 'string' && typeof vb === 'string') return va.localeCompare(vb);
    if (typeof va === 'number' && typeof vb === 'number') return va - vb;
    return String(va).localeCompare(String(vb));
  });
  if (sortOrder === 'desc') sorted.reverse();
  return sorted;
}

export function groupPhotos(photos: Photo[], groupBy: GroupBy): Map<string, Photo[]> {
  const map = new Map<string, Photo[]>();
  if (groupBy === 'none') {
    map.set('', photos);
    return map;
  }
  for (const p of photos) {
    let key = '';
    const dateStr = p.shot_at || p.created_at;
    if (groupBy === 'date' && dateStr) {
      key = dateStr.substring(0, 10);
    } else if (groupBy === 'month' && dateStr) {
      key = dateStr.substring(0, 7);
    } else if (groupBy === 'year' && dateStr) {
      key = dateStr.substring(0, 4);
    } else if (groupBy === 'camera') {
      key = [p.camera_brand, p.camera_model].filter(Boolean).join(' ') || '未知相机';
    }
    if (!map.has(key)) map.set(key, []);
    map.get(key)!.push(p);
  }
  return map;
}
