import { Modal } from "antd";
import { Photo } from "../../../stores/photoStore";
import { DETAIL_MODAL_WIDTH } from "../../../constants";
import { colors } from "../../../styles/theme";

interface PhotoDetailModalProps {
  photo: Photo | null;
  open: boolean;
  onClose: () => void;
}

export default function PhotoDetailModal({ photo, open, onClose }: PhotoDetailModalProps) {
  const groupTitleStyle: React.CSSProperties = {
    color: colors.textSecondary,
    fontSize: 12,
    fontWeight: 600,
    textTransform: "uppercase",
    letterSpacing: 1,
    marginBottom: 8,
  };

  const rowStyle: React.CSSProperties = {
    display: "flex",
    justifyContent: "space-between",
    alignItems: "center",
    padding: "5px 0",
  };

  const labelStyle: React.CSSProperties = {
    color: colors.textMuted,
    fontSize: 13,
  };

  const valueStyle: React.CSSProperties = {
    color: colors.textPrimary,
    fontSize: 13,
    textAlign: "right",
  };

  const groupStyle: React.CSSProperties = {
    padding: "14px 24px",
    borderBottom: `1px solid ${colors.border}`,
  };

  const hasDevice = photo && (photo.camera_brand || photo.camera_model || photo.lens_model);
  const hasParams = photo && (photo.shot_at || photo.iso || photo.aperture || photo.shutter_speed || photo.focal_length);

  return (
    <Modal
      title={photo?.filename}
      open={open}
      onCancel={onClose}
      footer={null}
      width={DETAIL_MODAL_WIDTH}
      styles={{ body: { padding: 0 } }}
    >
      {photo && (
        <div>
          <div style={groupStyle}>
            <div style={groupTitleStyle}>文件信息</div>
            <div style={rowStyle}>
              <span style={labelStyle}>文件类型</span>
              <span style={valueStyle}>{photo.file_type}</span>
            </div>
            <div style={rowStyle}>
              <span style={labelStyle}>文件大小</span>
              <span style={valueStyle}>{(photo.file_size / 1024 / 1024).toFixed(2)} MB</span>
            </div>
            {photo.width && photo.height && (
              <div style={rowStyle}>
                <span style={labelStyle}>分辨率</span>
                <span style={valueStyle}>{photo.width} × {photo.height}</span>
              </div>
            )}
            {photo.paired_id && (
              <div style={rowStyle}>
                <span style={labelStyle}>配对文件 ID</span>
                <span style={valueStyle}>{photo.paired_id}</span>
              </div>
            )}
          </div>

          {hasDevice && (
            <div style={groupStyle}>
              <div style={groupTitleStyle}>拍摄设备</div>
              {photo.camera_brand && (
                <div style={rowStyle}>
                  <span style={labelStyle}>相机品牌</span>
                  <span style={valueStyle}>{photo.camera_brand}</span>
                </div>
              )}
              {photo.camera_model && (
                <div style={rowStyle}>
                  <span style={labelStyle}>相机型号</span>
                  <span style={valueStyle}>{photo.camera_model}</span>
                </div>
              )}
              {photo.lens_model && (
                <div style={rowStyle}>
                  <span style={labelStyle}>镜头</span>
                  <span style={valueStyle}>{photo.lens_model}</span>
                </div>
              )}
            </div>
          )}

          {hasParams && (
            <div style={{ ...groupStyle, borderBottom: "none" }}>
              <div style={groupTitleStyle}>拍摄参数</div>
              {photo.shot_at && (
                <div style={rowStyle}>
                  <span style={labelStyle}>拍摄时间</span>
                  <span style={valueStyle}>{photo.shot_at}</span>
                </div>
              )}
              {photo.iso && (
                <div style={rowStyle}>
                  <span style={labelStyle}>ISO</span>
                  <span style={valueStyle}>{photo.iso}</span>
                </div>
              )}
              {photo.aperture && (
                <div style={rowStyle}>
                  <span style={labelStyle}>光圈</span>
                  <span style={valueStyle}>f/{photo.aperture}</span>
                </div>
              )}
              {photo.shutter_speed && (
                <div style={rowStyle}>
                  <span style={labelStyle}>快门</span>
                  <span style={valueStyle}>{photo.shutter_speed}</span>
                </div>
              )}
              {photo.focal_length && (
                <div style={rowStyle}>
                  <span style={labelStyle}>焦距</span>
                  <span style={valueStyle}>{photo.focal_length}mm</span>
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}
