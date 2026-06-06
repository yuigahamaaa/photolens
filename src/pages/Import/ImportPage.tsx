/**
 * 导入页面
 *
 * 职责：
 * 1. 选择来源目录（文件夹/SD卡/NAS）
 * 2. 扫描目录中的照片
 * 3. 预览待导入文件
 * 4. 执行导入操作
 *
 * 导入流程：
 * 选择来源 → 扫描 → 预览确认 → 导入 → 完成
 */

import { useState, useCallback } from "react";
import {
  Card,
  Button,
  Input,
  Table,
  Tag,
  Space,
  Steps,
  message,
  Progress,
  Alert,
} from "antd";
import {
  FolderOpenOutlined,
  FolderOutlined,
  ScanOutlined,
  ImportOutlined,
  CheckCircleOutlined,
} from "@ant-design/icons";
import { photoService, ScanResult, ImportResult } from "../../services/photoService";
import { cardStyle as cardStyleBase } from "../../styles/theme";
import { IMPORT_PREVIEW_PAGE_SIZE } from "../../constants";
import { isPathSafe } from "../../utils/path";

// 导入步骤
enum Step {
  SelectSource = 0,
  Scanning = 1,
  Preview = 2,
  Importing = 3,
  Done = 4,
}

function ImportPage() {
  // 当前步骤
  const [currentStep, setCurrentStep] = useState(Step.SelectSource);
  // 来源路径
  const [sourcePath, setSourcePath] = useState("");
  // 扫描结果
  const [scanResult, setScanResult] = useState<ScanResult | null>(null);
  // 选中的文件路径
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  // 项目名称
  const [projectName, setProjectName] = useState("");
  // 导入进度
  const [importing, setImporting] = useState(false);
  // 导入结果
  const [importResult, setImportResult] = useState<ImportResult | null>(null);

  // 扫描来源目录
  const handleScan = async () => {
    if (!sourcePath.trim()) {
      message.warning("请输入来源路径");
      return;
    }
    if (!isPathSafe(sourcePath)) {
      message.warning("路径不安全，请检查是否包含非法字符");
      return;
    }

    setCurrentStep(Step.Scanning);
    try {
      const result = await photoService.scanSource("local_folder", sourcePath, true);
      setScanResult(result);

      // 默认选中所有文件
      const allPaths = result.groups.flatMap((g) => g.files.map((f) => f.path));
      setSelectedPaths(allPaths);

      // 自动生成项目名
      if (!projectName) {
        const date = new Date().toISOString().slice(0, 10).replace(/-/g, "");
        setProjectName(`${date}_导入`);
      }

      setCurrentStep(Step.Preview);
      message.success(`扫描完成，找到 ${result.total_files} 个文件`);
    } catch (err: unknown) {
      message.error(`扫描失败: ${String(err)}`);
      setCurrentStep(Step.SelectSource);
    }
  };

  // 执行导入
  const handleImport = async () => {
    if (selectedPaths.length === 0) {
      message.warning("请选择要导入的文件");
      return;
    }
    if (!projectName.trim()) {
      message.warning("请输入项目名称");
      return;
    }

    setImporting(true);
    setCurrentStep(Step.Importing);

    try {
      const result = await photoService.importPhotos({
        source_paths: selectedPaths,
        project_name: projectName,
      });
      setImportResult(result);
      setCurrentStep(Step.Done);
      message.success(`导入完成: 成功 ${result.imported} 张，跳过 ${result.skipped} 张`);
    } catch (err: unknown) {
      message.error(`导入失败: ${String(err)}`);
      setCurrentStep(Step.Preview);
    } finally {
      setImporting(false);
    }
  };

  // 重新开始
  const handleReset = () => {
    setCurrentStep(Step.SelectSource);
    setSourcePath("");
    setScanResult(null);
    setSelectedPaths([]);
    setProjectName("");
    setImportResult(null);
  };

  const handleBrowse = useCallback(async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false });
      if (selected) {
        setSourcePath(selected as string);
      }
    } catch (err) {
      console.error("选择文件夹失败:", err);
    }
  }, []);


  // 表格列定义（待导入文件列表）
  const columns = [
    {
      title: "文件名",
      dataIndex: "filename",
      key: "filename",
      ellipsis: true,
    },
    {
      title: "类型",
      dataIndex: "file_type",
      key: "file_type",
      width: 80,
      render: (type: string) => (
        <Tag color={type === "raw" ? "orange" : "blue"}>
          {type.toUpperCase()}
        </Tag>
      ),
    },
    {
      title: "品牌",
      dataIndex: "brand",
      key: "brand",
      width: 80,
      render: (brand: string | null) => brand ? <Tag>{brand}</Tag> : "-",
    },
    {
      title: "大小",
      dataIndex: "file_size",
      key: "file_size",
      width: 100,
      render: (size: number) => `${(size / 1024 / 1024).toFixed(1)} MB`,
    },
  ];

  // 扫描结果转为表格数据
  const tableData = scanResult
    ? scanResult.groups.flatMap((g) => g.files)
    : [];

  return (
    <div>
      {/* 步骤条 */}
      <Steps
        current={currentStep}
        style={{ marginBottom: 24 }}
        items={[
          { title: "选择来源", icon: <FolderOpenOutlined /> },
          { title: "扫描中", icon: <ScanOutlined /> },
          { title: "预览确认", icon: <ImportOutlined /> },
          { title: "导入中", icon: <ImportOutlined /> },
          { title: "完成", icon: <CheckCircleOutlined /> },
        ]}
      />

      {/* 步骤 1：选择来源 */}
      {currentStep === Step.SelectSource && (
        <Card title="选择导入来源" style={cardStyleBase}>
          <Space direction="vertical" style={{ width: "100%" }}>
            <Alert
              message="支持任意文件夹、SD卡、外置硬盘等来源"
              type="info"
              showIcon
            />
            <div style={{ display: "flex", gap: 8 }}>
              <Input
                placeholder="输入文件夹路径，如 D:\Photos 或 /Volumes/SD_CARD/DCIM"
                value={sourcePath}
                onChange={(e) => setSourcePath(e.target.value)}
                size="large"
                style={{ flex: 1 }}
              />
              <Button icon={<FolderOutlined />} size="large" onClick={handleBrowse}>
                浏览...
              </Button>
            </div>
            <p style={{ color: "#999", fontSize: 12, margin: 0 }}>
              也可以直接拖拽文件夹到此处
            </p>
            <Button
              type="primary"
              icon={<ScanOutlined />}
              onClick={handleScan}
              size="large"
            >
              扫描
            </Button>
          </Space>
        </Card>
      )}

      {/* 步骤 2：扫描中 */}
      {currentStep === Step.Scanning && (
        <Card title="正在扫描..." style={cardStyleBase}>
          <div style={{ textAlign: "center", padding: 40 }}>
            <Progress type="circle" percent={100} status="active" />
            <p style={{ marginTop: 16 }}>正在扫描目录中的照片文件...</p>
          </div>
        </Card>
      )}

      {/* 步骤 3：预览确认 */}
      {currentStep === Step.Preview && scanResult && (
        <Card title="预览待导入文件" style={cardStyleBase}>
          <Space direction="vertical" style={{ width: "100%" }}>
            {/* 扫描结果统计 */}
            <Alert
              message={`找到 ${scanResult.total_files} 个文件（RAW: ${scanResult.raw_count}，JPG: ${scanResult.jpg_count}）`}
              type="success"
              showIcon
            />

            {/* 项目名称输入 */}
            <Input
              placeholder="输入项目名称（如：20240101_漫展_Cos角色名）"
              value={projectName}
              onChange={(e) => setProjectName(e.target.value)}
              size="large"
            />

            {/* 文件列表 */}
            <Table
              dataSource={tableData}
              columns={columns}
              rowKey="path"
              size="small"
              pagination={{ pageSize: IMPORT_PREVIEW_PAGE_SIZE }}
              scroll={{ y: 400 }}
            />

            {/* 操作按钮 */}
            <Space>
              <Button onClick={handleScan}>重新扫描</Button>
              <Button type="primary" onClick={handleImport} loading={importing}>
                开始导入 ({selectedPaths.length} 个文件)
              </Button>
            </Space>
          </Space>
        </Card>
      )}

      {/* 步骤 4：导入中 */}
      {currentStep === Step.Importing && (
        <Card title="正在导入..." style={cardStyleBase}>
          <div style={{ textAlign: "center", padding: 40 }}>
            <Progress type="circle" percent={100} status="active" />
            <p style={{ marginTop: 16 }}>正在导入照片，请勿关闭应用...</p>
          </div>
        </Card>
      )}

      {/* 步骤 5：完成 */}
      {currentStep === Step.Done && importResult && (
        <Card title="导入完成" style={cardStyleBase}>
          <Space direction="vertical" style={{ width: "100%" }}>
            <Alert
              message={`成功导入 ${importResult.imported} 张照片`}
              description={
                <div>
                  <p>总计: {importResult.total} 张</p>
                  <p>成功: {importResult.imported} 张</p>
                  <p>跳过（已存在）: {importResult.skipped} 张</p>
                  <p>失败: {importResult.failed} 张</p>
                  {importResult.errors.length > 0 && (
                    <div>
                      <p>错误信息:</p>
                      {importResult.errors.map((e: string, i: number) => (
                        <p key={i} style={{ color: "#ff4d4f" }}>  {e}</p>
                      ))}
                    </div>
                  )}
                </div>
              }
              type="success"
              showIcon
            />
            <Space>
              <Button type="primary" onClick={handleReset}>
                继续导入
              </Button>
              <Button href="/">去图库查看</Button>
            </Space>
          </Space>
        </Card>
      )}
    </div>
  );
}

export default ImportPage;
