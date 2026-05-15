# PhotoLens AI 模型下载脚本
# 下载 InsightFace 的 SCRFD 检测模型和 ArcFace 特征提取模型
# 用法: .\scripts\download-models.ps1

$ErrorActionPreference = "Stop"

$modelsDir = "$PSScriptRoot\..\src-tauri\resources\models"
$hfMirror = "https://hf-mirror.com/deepinsight/insightface/resolve/main/models/buffalo_l"
$hfOrigin = "https://huggingface.co/deepinsight/insightface/resolve/main/models/buffalo_l"

$models = @(
    @{ Name = "det_10g.onnx"; Desc = "SCRFD 人脸检测 (~16MB)" },
    @{ Name = "w600k_r50.onnx"; Desc = "ArcFace 特征提取 (~30MB)" }
)

# 创建目录
New-Item -ItemType Directory -Force -Path $modelsDir | Out-Null

Write-Host "PhotoLens AI 模型下载" -ForegroundColor Cyan
Write-Host "目标目录: $modelsDir" -ForegroundColor Gray
Write-Host ""

foreach ($model in $models) {
    $targetPath = Join-Path $modelsDir $model.Name

    if (Test-Path $targetPath) {
        $size = (Get-Item $targetPath).Length
        if ($size -gt 1000) {
            Write-Host "[跳过] $($model.Name) 已存在 ($([math]::Round($size/1MB, 1))MB)" -ForegroundColor Yellow
            continue
        }
    }

    Write-Host "[下载] $($model.Desc) - $($model.Name)..." -ForegroundColor Green

    # 先尝试镜像，失败则用原始源
    $downloaded = $false
    foreach ($baseUrl in @($hfMirror, $hfOrigin)) {
        $url = "$baseUrl/$($model.Name)"
        try {
            Write-Host "  尝试: $url" -ForegroundColor Gray
            Invoke-WebRequest -Uri $url -OutFile $targetPath -UseBasicParsing -TimeoutSec 60
            $size = (Get-Item $targetPath).Length
            if ($size -gt 1000) {
                Write-Host "  成功! ($([math]::Round($size/1MB, 1))MB)" -ForegroundColor Green
                $downloaded = $true
                break
            }
        } catch {
            Write-Host "  失败: $_" -ForegroundColor DarkGray
        }
    }

    if (-not $downloaded) {
        Write-Host "[错误] $($model.Name) 下载失败，请手动下载:" -ForegroundColor Red
        Write-Host "  $hfOrigin/$($model.Name)" -ForegroundColor White
        Write-Host "  放置到: $targetPath" -ForegroundColor White
    }
}

Write-Host ""
Write-Host "完成! 模型目录: $modelsDir" -ForegroundColor Cyan
Get-ChildItem $modelsDir -Filter "*.onnx" | ForEach-Object {
    Write-Host "  $($_.Name) ($([math]::Round($_.Length/1MB, 1))MB)" -ForegroundColor Gray
}
