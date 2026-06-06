import React, { useMemo } from 'react';
import { Input, Select, Slider, DatePicker, Button, Space, Tag, Row, Col, Switch } from 'antd';
import { SearchOutlined, HeartOutlined, FilterOutlined, ClearOutlined } from '@ant-design/icons';
import { useGalleryStore } from '../../stores/galleryStore';
import type { Photo } from '../../stores/photoStore';
import dayjs from 'dayjs';

const { RangePicker } = DatePicker;

interface Props {
  photos: Photo[];
}

export const FilterPanel: React.FC<Props> = ({ photos }) => {
  const { filters, setFilters, resetFilters } = useGalleryStore();

  const cameraBrands = useMemo(() => {
    const set = new Set<string>();
    photos.forEach((p) => { if (p.camera_brand) set.add(p.camera_brand); });
    return Array.from(set).sort();
  }, [photos]);

  const cameraModels = useMemo(() => {
    const set = new Set<string>();
    photos.forEach((p) => { if (p.camera_model) set.add(p.camera_model); });
    return Array.from(set).sort();
  }, [photos]);

  const activeFilterCount = useMemo(() => {
    let n = 0;
    if (filters.file_type) n++;
    if (filters.min_rating > 0) n++;
    if (filters.camera_brand) n++;
    if (filters.camera_model) n++;
    if (filters.date_from || filters.date_to) n++;
    if (filters.keyword) n++;
    if (filters.is_favorite !== null) n++;
    return n;
  }, [filters]);

  return (
    <div style={{ padding: '12px 0' }}>
      <Row gutter={[12, 12]}>
        <Col span={24}>
          <Input
            prefix={<SearchOutlined />}
            placeholder="搜索文件名、相机、镜头…"
            value={filters.keyword}
            onChange={(e) => setFilters({ keyword: e.target.value })}
            allowClear
            size="small"
          />
        </Col>
        <Col span={8}>
          <Select
            placeholder="文件类型"
            value={filters.file_type}
            onChange={(v) => setFilters({ file_type: v })}
            allowClear
            size="small"
            style={{ width: '100%' }}
            options={[
              { label: 'JPG', value: 'jpg' },
              { label: 'PNG', value: 'png' },
              { label: 'RAW', value: 'raw' },
              { label: 'TIFF', value: 'tiff' },
              { label: 'WebP', value: 'webp' },
              { label: 'HEIC', value: 'heic' },
            ]}
          />
        </Col>
        <Col span={8}>
          <Select
            placeholder="相机品牌"
            value={filters.camera_brand}
            onChange={(v) => setFilters({ camera_brand: v })}
            allowClear
            size="small"
            style={{ width: '100%' }}
            options={cameraBrands.map((b) => ({ label: b, value: b }))}
          />
        </Col>
        <Col span={8}>
          <Select
            placeholder="相机型号"
            value={filters.camera_model}
            onChange={(v) => setFilters({ camera_model: v })}
            allowClear
            size="small"
            style={{ width: '100%' }}
            options={cameraModels.map((m) => ({ label: m, value: m }))}
          />
        </Col>
        <Col span={24}>
          <div style={{ fontSize: 12, color: 'rgba(255,255,255,0.45)', marginBottom: 4 }}>评分范围</div>
          <Slider
            range
            min={0}
            max={5}
            value={[filters.min_rating, filters.max_rating]}
            onChange={([min, max]) => setFilters({ min_rating: min, max_rating: max })}
            marks={{ 0: '0', 1: '1', 2: '2', 3: '3', 4: '4', 5: '5' }}
          />
        </Col>
        <Col span={24}>
          <div style={{ fontSize: 12, color: 'rgba(255,255,255,0.45)', marginBottom: 4 }}>拍摄日期</div>
          <RangePicker
            size="small"
            style={{ width: '100%' }}
            value={filters.date_from && filters.date_to ? [dayjs(filters.date_from), dayjs(filters.date_to)] : null}
            onChange={(dates) => {
              if (dates) {
                setFilters({
                  date_from: dates[0]!.format('YYYY-MM-DD'),
                  date_to: dates[1]!.format('YYYY-MM-DD'),
                });
              } else {
                setFilters({ date_from: null, date_to: null });
              }
            }}
          />
        </Col>
        <Col span={12}>
          <Space size={8}>
            <span style={{ fontSize: 12, color: 'rgba(255,255,255,0.45)' }}>收藏</span>
            <Switch
              size="small"
              checked={filters.is_favorite === true}
              onChange={(v) => setFilters({ is_favorite: v ? true : null })}
            />
          </Space>
        </Col>
        <Col span={12} style={{ textAlign: 'right' }}>
          {activeFilterCount > 0 && (
            <Button
              size="small"
              icon={<ClearOutlined />}
              onClick={resetFilters}
            >
              清除筛选
              <Tag color="rgba(255,255,255,0.15)" style={{ marginLeft: 4 }}>{activeFilterCount}</Tag>
            </Button>
          )}
        </Col>
      </Row>
    </div>
  );
};
