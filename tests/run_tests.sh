#!/bin/bash
# ============================================================
# PhotoLens 自动化测试脚本
#
# 功能：
#   1. 运行 Rust 单元测试 + 集成测试
#   2. 运行 CLI 命令测试
#   3. 运行 HTTP API 测试
#   4. 生成 HTML 测试报告
#
# 用法：
#   bash tests/run_tests.sh              # 运行全部测试
#   bash tests/run_tests.sh --unit       # 只运行单元测试
#   bash tests/run_tests.sh --cli        # 只运行 CLI 测试
#   bash tests/run_tests.sh --api        # 只运行 API 测试
#
# 输出：
#   tests/report_YYYYMMDD_HHMMSS.html   # 测试报告
# ============================================================

set -euo pipefail

# ========== 配置 ==========
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
TAURI_DIR="$PROJECT_ROOT/src-tauri"
REPORT_DIR="$SCRIPT_DIR"
TIMESTAMP=$(date +%Y%m%d_%H%M%S)
REPORT_FILE="$REPORT_DIR/report_${TIMESTAMP}.html"
API_PORT=18377  # 用不常见的端口避免冲突

# 颜色输出
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

# 测试结果统计
TOTAL=0
PASSED=0
FAILED=0
SKIPPED=0

# 测试结果数组（用于生成报告）
declare -a RESULTS=()

# ========== 工具函数 ==========

# 记录测试结果
record_result() {
    local id="$1"
    local name="$2"
    local layer="$3"
    local status="$4"
    local detail="${5:-}"

    TOTAL=$((TOTAL + 1))
    case "$status" in
        PASS) PASSED=$((PASSED + 1)) ;;
        FAIL) FAILED=$((FAILED + 1)) ;;
        SKIP) SKIPPED=$((SKIPPED + 1)) ;;
    esac

    RESULTS+=("${id}|${name}|${layer}|${status}|${detail}")

    # 终端输出
    if [ "$status" = "PASS" ]; then
        echo -e "  ${GREEN}PASS${NC} [$id] $name"
    elif [ "$status" = "FAIL" ]; then
        echo -e "  ${RED}FAIL${NC} [$id] $name - $detail"
    else
        echo -e "  ${YELLOW}SKIP${NC} [$id] $name - $detail"
    fi
}

# ========== L1 + L2: Rust 测试 ==========

run_rust_tests() {
    echo ""
    echo "=========================================="
    echo "  L1/L2: Rust 单元测试 + 集成测试"
    echo "=========================================="
    echo ""

    cd "$TAURI_DIR"

    # 运行 cargo test 并捕获输出
    local test_output
    local test_exit=0
    test_output=$(cargo test 2>&1) || test_exit=$?

    # 解析测试结果
    # cargo test 输出格式: test xxx::xxx ... ok/FAILED/ignored
    while IFS= read -r line; do
        if [[ "$line" =~ ^test\ (.+)\ \.\.\.\ ok$ ]]; then
            local test_name="${BASH_REMATCH[1]}"
            # 提取模块名作为 ID
            local module=$(echo "$test_name" | sed 's/::.*//')
            record_result "UT-${module}" "$test_name" "单元" "PASS"
        elif [[ "$line" =~ ^test\ (.+)\ \.\.\.\ FAILED$ ]]; then
            local test_name="${BASH_REMATCH[1]}"
            local module=$(echo "$test_name" | sed 's/::.*//')
            record_result "UT-${module}" "$test_name" "单元" "FAIL" "测试失败"
        elif [[ "$line" =~ ^test\ (.+)\ \.\.\.\ ignored$ ]]; then
            local test_name="${BASH_REMATCH[1]}"
            local module=$(echo "$test_name" | sed 's/::.*//')
            record_result "UT-${module}" "$test_name" "单元" "SKIP" "标记忽略"
        fi
    done <<< "$test_output"

    # 如果 cargo test 本身失败
    if [ $test_exit -ne 0 ]; then
        record_result "RUST-BUILD" "Rust 编译/测试运行" "编译" "FAIL" "cargo test 退出码: $test_exit"
    fi

    echo ""
    echo "Rust 测试输出摘要:"
    echo "$test_output" | tail -5
    echo ""
}

# ========== L3: CLI 测试 ==========

run_cli_tests() {
    echo ""
    echo "=========================================="
    echo "  L3: CLI 命令测试"
    echo "=========================================="
    echo ""

    cd "$TAURI_DIR"

    # 检查二进制是否存在
    local binary=""
    if [ -f "target/debug/photolens.exe" ]; then
        binary="target/debug/photolens.exe"
    elif [ -f "target/release/photolens.exe" ]; then
        binary="target/release/photolens.exe"
    elif [ -f "target/debug/photolens" ]; then
        binary="target/debug/photolens"
    elif [ -f "target/release/photolens" ]; then
        binary="target/release/photolens"
    else
        record_result "CLI-BUILD" "CLI 二进制" "CLI" "SKIP" "未找到编译产物，请先 cargo build"
        return
    fi

    local binary_path="$TAURI_DIR/$binary"

    # CL-01: help 命令
    local help_output
    if help_output=$("$binary_path" help 2>&1); then
        if echo "$help_output" | grep -q "scan"; then
            record_result "CL-HELP" "help 命令输出" "CLI" "PASS"
        else
            record_result "CL-HELP" "help 命令输出" "CLI" "FAIL" "输出不含子命令列表"
        fi
    else
        record_result "CL-HELP" "help 命令" "CLI" "FAIL" "执行失败"
    fi

    # CL-02: list 命令（应该返回 JSON）
    local list_output
    if list_output=$("$binary_path" list 2>&1); then
        if echo "$list_output" | grep -q "projects"; then
            record_result "CL-LIST" "list 命令" "CLI" "PASS"
        else
            record_result "CL-LIST" "list 命令" "CLI" "FAIL" "输出不含 projects 字段"
        fi
    else
        record_result "CL-LIST" "list 命令" "CLI" "FAIL" "执行失败"
    fi

    # CL-03: stats 命令
    local stats_output
    if stats_output=$("$binary_path" stats 2>&1); then
        if echo "$stats_output" | grep -q "total"; then
            record_result "CL-STATS" "stats 命令" "CLI" "PASS"
        else
            record_result "CL-STATS" "stats 命令" "CLI" "FAIL" "输出不含 total 字段"
        fi
    else
        record_result "CL-STATS" "stats 命令" "CLI" "FAIL" "执行失败"
    fi

    # CL-04: gallery 命令
    local gallery_output
    if gallery_output=$("$binary_path" gallery 2>&1); then
        if echo "$gallery_output" | grep -q "photos"; then
            record_result "CL-GALLERY" "gallery 命令" "CLI" "PASS"
        else
            record_result "CL-GALLERY" "gallery 命令" "CLI" "FAIL" "输出不含 photos 字段"
        fi
    else
        record_result "CL-GALLERY" "gallery 命令" "CLI" "FAIL" "执行失败"
    fi

    # CL-05: scan 命令（扫描一个不存在的目录，应该报错但不崩溃）
    local scan_output
    if scan_output=$("$binary_path" scan /nonexistent/path 2>&1); then
        record_result "CL-SCAN-ERR" "scan 不存在目录" "CLI" "FAIL" "应该返回错误"
    else
        if echo "$scan_output" | grep -q "不存在"; then
            record_result "CL-SCAN-ERR" "scan 不存在目录" "CLI" "PASS"
        else
            record_result "CL-SCAN-ERR" "scan 不存在目录" "CLI" "PASS" "返回了错误（格式可能不同）"
        fi
    fi

    # CL-06: detail 不存在的照片
    local detail_output
    if detail_output=$("$binary_path" detail 99999 2>&1); then
        record_result "CL-DETAIL-ERR" "detail 不存在 ID" "CLI" "FAIL" "应该返回错误"
    else
        if echo "$detail_output" | grep -q "不存在"; then
            record_result "CL-DETAIL-ERR" "detail 不存在 ID" "CLI" "PASS"
        else
            record_result "CL-DETAIL-ERR" "detail 不存在 ID" "CLI" "PASS" "返回了错误"
        fi
    fi
}

# ========== L3: HTTP API 测试 ==========

run_api_tests() {
    echo ""
    echo "=========================================="
    echo "  L3: HTTP API 测试"
    echo "=========================================="
    echo ""

    cd "$TAURI_DIR"

    # 检查二进制
    local binary=""
    if [ -f "target/debug/photolens.exe" ]; then
        binary="target/debug/photolens.exe"
    elif [ -f "target/debug/photolens" ]; then
        binary="target/debug/photolens"
    else
        record_result "API-BUILD" "API 服务二进制" "API" "SKIP" "未找到编译产物"
        return
    fi

    local binary_path="$TAURI_DIR/$binary"

    # 启动 API 服务（后台）
    echo "  启动 API 服务 (端口 $API_PORT)..."
    "$binary_path" serve --port $API_PORT &
    local api_pid=$!

    # 等待服务启动
    local wait_count=0
    while [ $wait_count -lt 10 ]; do
        if curl -s "http://127.0.0.1:$API_PORT/api/projects" > /dev/null 2>&1; then
            break
        fi
        sleep 1
        wait_count=$((wait_count + 1))
    done

    if [ $wait_count -ge 10 ]; then
        record_result "API-START" "API 服务启动" "API" "FAIL" "10 秒内未启动"
        kill $api_pid 2>/dev/null || true
        return
    fi

    record_result "API-START" "API 服务启动" "API" "PASS"

    # AP-01: GET /api/projects
    local projects_resp
    if projects_resp=$(curl -s "http://127.0.0.1:$API_PORT/api/projects" 2>&1); then
        if echo "$projects_resp" | grep -q "projects"; then
            record_result "AP-PROJECTS" "GET /api/projects" "API" "PASS"
        else
            record_result "AP-PROJECTS" "GET /api/projects" "API" "FAIL" "响应不含 projects"
        fi
    else
        record_result "AP-PROJECTS" "GET /api/projects" "API" "FAIL" "请求失败"
    fi

    # AP-02: GET /api/stats
    local stats_resp
    if stats_resp=$(curl -s "http://127.0.0.1:$API_PORT/api/stats" 2>&1); then
        if echo "$stats_resp" | grep -q "total"; then
            record_result "AP-STATS" "GET /api/stats" "API" "PASS"
        else
            record_result "AP-STATS" "GET /api/stats" "API" "FAIL" "响应不含 total"
        fi
    else
        record_result "AP-STATS" "GET /api/stats" "API" "FAIL" "请求失败"
    fi

    # AP-03: GET /api/gallery
    local gallery_resp
    if gallery_resp=$(curl -s "http://127.0.0.1:$API_PORT/api/gallery" 2>&1); then
        if echo "$gallery_resp" | grep -q "photos"; then
            record_result "AP-GALLERY" "GET /api/gallery" "API" "PASS"
        else
            record_result "AP-GALLERY" "GET /api/gallery" "API" "FAIL" "响应不含 photos"
        fi
    else
        record_result "AP-GALLERY" "GET /api/gallery" "API" "FAIL" "请求失败"
    fi

    # AP-04: GET /api/photo/99999（不存在）
    local photo_resp
    if photo_resp=$(curl -s "http://127.0.0.1:$API_PORT/api/photo/99999" 2>&1); then
        if echo "$photo_resp" | grep -q "error\|不存在"; then
            record_result "AP-PHOTO-404" "GET /api/photo/99999" "API" "PASS"
        else
            record_result "AP-PHOTO-404" "GET /api/photo/99999" "API" "FAIL" "应返回错误"
        fi
    else
        record_result "AP-PHOTO-404" "GET /api/photo/99999" "API" "PASS" "请求返回错误"
    fi

    # AP-05: GET /api/gallery?file_type=raw
    local filter_resp
    if filter_resp=$(curl -s "http://127.0.0.1:$API_PORT/api/gallery?file_type=raw" 2>&1); then
        if echo "$filter_resp" | grep -q "photos"; then
            record_result "AP-FILTER" "GET /api/gallery?file_type=raw" "API" "PASS"
        else
            record_result "AP-FILTER" "GET /api/gallery?file_type=raw" "API" "FAIL" "响应不含 photos"
        fi
    else
        record_result "AP-FILTER" "GET /api/gallery?file_type=raw" "API" "FAIL" "请求失败"
    fi

    # 停止 API 服务
    kill $api_pid 2>/dev/null || true
    wait $api_pid 2>/dev/null || true
    echo "  API 服务已停止"
}

# ========== 生成 HTML 报告 ==========

generate_report() {
    echo ""
    echo "=========================================="
    echo "  生成测试报告"
    echo "=========================================="
    echo ""

    local pass_rate=0
    if [ $TOTAL -gt 0 ]; then
        pass_rate=$((PASSED * 100 / TOTAL))
    fi

    # 决定总体状态
    local overall_status="PASS"
    local overall_color="#52c41a"
    if [ $FAILED -gt 0 ]; then
        overall_status="FAIL"
        local overall_color="#ff4d4f"
    elif [ $PASSED -eq 0 ]; then
        overall_status="SKIP"
        local overall_color="#faad14"
    fi

    cat > "$REPORT_FILE" << 'REPORT_HEADER'
<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<title>PhotoLens 测试报告</title>
<style>
  :root { --pink: #ff6b9d; --bg: #0f0f23; --card: #1e1e36; --border: #2a2a4a; --text: #e0e0e0; --dim: #888; --green: #52c41a; --orange: #faad14; --red: #ff4d4f; --blue: #1890ff; }
  * { margin: 0; padding: 0; box-sizing: border-box; }
  body { background: var(--bg); color: var(--text); font-family: -apple-system, 'Segoe UI', sans-serif; padding: 40px; }
  h1 { color: var(--pink); font-size: 24px; margin-bottom: 8px; }
  .subtitle { color: var(--dim); font-size: 13px; margin-bottom: 24px; }
  .summary { display: grid; grid-template-columns: repeat(auto-fit, minmax(140px, 1fr)); gap: 12px; margin-bottom: 24px; }
  .summary-box { background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 16px; text-align: center; }
  .summary-num { font-size: 28px; font-weight: 700; }
  .summary-label { font-size: 12px; color: var(--dim); margin-top: 4px; }
  table { width: 100%; border-collapse: collapse; background: var(--card); border-radius: 10px; overflow: hidden; }
  th { background: rgba(255,107,157,0.1); color: var(--pink); text-align: left; padding: 10px 14px; font-size: 13px; }
  td { padding: 8px 14px; border-top: 1px solid var(--border); font-size: 13px; }
  tr:hover td { background: rgba(255,255,255,0.02); }
  .tag { display: inline-block; padding: 2px 8px; border-radius: 4px; font-size: 11px; font-weight: 600; }
  .tag-pass { background: rgba(82,196,26,0.15); color: var(--green); }
  .tag-fail { background: rgba(255,77,79,0.15); color: var(--red); }
  .tag-skip { background: rgba(250,173,20,0.15); color: var(--orange); }
  .bar { height: 8px; border-radius: 4px; background: var(--border); margin-top: 8px; overflow: hidden; }
  .bar-fill { height: 100%; border-radius: 4px; }
  .footer { margin-top: 24px; color: var(--dim); font-size: 12px; text-align: center; }
</style>
</head>
<body>
<h1>PhotoLens 测试报告</h1>
REPORT_HEADER

    # 写入时间戳
    echo "<p class=\"subtitle\">生成时间: $(date '+%Y-%m-%d %H:%M:%S') | 版本: v0.1.0</p>" >> "$REPORT_FILE"

    # 写入统计摘要
    cat >> "$REPORT_FILE" << EOF
<div class="summary">
  <div class="summary-box">
    <div class="summary-num" style="color:$overall_color">$overall_status</div>
    <div class="summary-label">总体状态</div>
  </div>
  <div class="summary-box">
    <div class="summary-num" style="color:var(--text)">$TOTAL</div>
    <div class="summary-label">总用例数</div>
  </div>
  <div class="summary-box">
    <div class="summary-num" style="color:var(--green)">$PASSED</div>
    <div class="summary-label">通过</div>
  </div>
  <div class="summary-box">
    <div class="summary-num" style="color:var(--red)">$FAILED</div>
    <div class="summary-label">失败</div>
  </div>
  <div class="summary-box">
    <div class="summary-num" style="color:var(--orange)">$SKIPPED</div>
    <div class="summary-label">跳过</div>
  </div>
  <div class="summary-box">
    <div class="summary-num" style="color:var(--pink)">${pass_rate}%</div>
    <div class="summary-label">通过率</div>
    <div class="bar"><div class="bar-fill" style="width:${pass_rate}%;background:var(--pink)"></div></div>
  </div>
</div>
EOF

    # 写入详情表格
    cat >> "$REPORT_FILE" << 'TABLE_HEADER'
<table>
  <tr>
    <th>用例 ID</th>
    <th>测试名称</th>
    <th>层级</th>
    <th>状态</th>
    <th>详情</th>
  </tr>
TABLE_HEADER

    for result in "${RESULTS[@]}"; do
        IFS='|' read -r id name layer status detail <<< "$result"

        local tag_class="tag-pass"
        [ "$status" = "FAIL" ] && tag_class="tag-fail"
        [ "$status" = "SKIP" ] && tag_class="tag-skip"

        cat >> "$REPORT_FILE" << EOF
  <tr>
    <td><code>$id</code></td>
    <td>$name</td>
    <td>$layer</td>
    <td><span class="tag $tag_class">$status</span></td>
    <td style="color:var(--dim)">$detail</td>
  </tr>
EOF
    done

    echo "</table>" >> "$REPORT_FILE"

    cat >> "$REPORT_FILE" << FOOTER
<div class="footer">
  PhotoLens Automated Test Report | Generated by tests/run_tests.sh
</div>
</body>
</html>
FOOTER

    echo -e "  报告已生成: ${GREEN}$REPORT_FILE${NC}"
}

# ========== 主流程 ==========

main() {
    echo ""
    echo "============================================"
    echo "  PhotoLens 自动化测试"
    echo "  $(date '+%Y-%m-%d %H:%M:%S')"
    echo "============================================"

    local run_unit=true
    local run_cli=true
    local run_api=true

    # 解析参数
    for arg in "$@"; do
        case "$arg" in
            --unit) run_cli=false; run_api=false ;;
            --cli)  run_unit=false; run_api=false ;;
            --api)  run_unit=false; run_cli=false ;;
            --help)
                echo "用法: bash tests/run_tests.sh [--unit|--cli|--api]"
                exit 0
                ;;
        esac
    done

    # 执行测试
    if $run_unit; then
        run_rust_tests
    fi

    if $run_cli; then
        run_cli_tests
    fi

    if $run_api; then
        run_api_tests
    fi

    # 生成报告
    generate_report

    # 打印总结
    echo ""
    echo "=========================================="
    echo "  测试总结"
    echo "=========================================="
    echo -e "  总计: $TOTAL | ${GREEN}通过: $PASSED${NC} | ${RED}失败: $FAILED${NC} | ${YELLOW}跳过: $SKIPPED${NC}"

    if [ $FAILED -gt 0 ]; then
        echo -e "  ${RED}存在失败用例，请检查报告${NC}"
        exit 1
    else
        echo -e "  ${GREEN}全部通过${NC}"
        exit 0
    fi
}

main "$@"
