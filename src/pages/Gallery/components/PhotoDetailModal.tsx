import { Modal } from "antd";
import { Photo } from "../../../stores/photoStore";
import { DETAIL_MODAL_WIDTH } from "../../../constants";

interface PhotoDetailModalProps {
  photo: Photo | null;
  open: boolean;
  onClose: () => void;
}

export default function PhotoDetailModal({ photo, open, onClose }: PhotoDetailModalProps) {
  return (
    <Modal
      title={photo?.filename}
      open={open}
      onCancel={onClose}
      footer={null}
      width={DETAIL_MODAL_WIDTH}
    >
      {photo && (
        <div>
          <p><strong>文件类型:</strong> {photo.file_type}</p>
          <p><strong>文件大小:</strong> {(photo.file_size / 1024 / 1024).toFixed(2)} MB</p>
          {photo.camera_brand && <p><strong>相机品牌:</strong> {photo.camera_brand}</p>}
          {photo.camera_model && <p><strong>相机型号:</strong> {photo.camera_model}</p>}
          {photo.lens_model && <p><strong>镜头:</strong> {photo.lens_model}</p>}
          {photo.shot_at && <p><strong>拍摄时间:</strong> {photo.shot_at}</p>}
          {photo.iso && <p><strong>ISO:</strong> {photo.iso}</p>}
          {photo.aperture && <p><strong>光圈:</strong> f/{photo.aperture}</p>}
          {photo.shutter_speed && <p><strong>快门:</strong> {photo.shutter_speed}</p>}
          {photo.focal_length && <p><strong>焦距:</strong> {photo.focal_length}mm</p>}
          {photo.width && photo.height && (
            <p><strong>分辨率:</strong> {photo.width} x {photo.height}</p>
          )}
          {photo.paired_id && <p><strong>配对文件 ID:</strong> {photo.paired_id}</p>}
        </div>
      )}
    </Modal>
  );
}
