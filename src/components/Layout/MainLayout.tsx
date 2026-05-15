/**
 * 主布局组件
 *
 * 职责：
 * 1. 提供侧边栏导航
 * 2. 渲染页面内容区域
 * 3. 响应式适配（桌面侧边栏 / 移动端底部导航）
 *
 * 布局结构：
 * ┌──────────────────────────────────────┐
 * │  侧边栏  │       内容区域            │
 * │  (导航)   │    (子页面渲染)           │
 * │          │                           │
 * └──────────────────────────────────────┘
 */

import { ReactNode, useEffect } from "react";
import { Layout, Menu, Tag, Tooltip } from "antd";
import {
  PictureOutlined,
  ImportOutlined,
  ClockCircleOutlined,
  TeamOutlined,
  SettingOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  FolderOutlined,
  LogoutOutlined,
} from "@ant-design/icons";
import { useNavigate, useLocation } from "react-router-dom";
import { useAppStore } from "../../stores/appStore";
import { usePhotoStore } from "../../stores/photoStore";
import { colors, sidebarStyle, headerStyle, contentStyle } from "../../styles/theme";
import { SIDEBAR_WIDTH } from "../../constants";
import { initFaceEventListeners } from "../../stores/faceStore";

const { Sider, Content, Header } = Layout;

// 组件 Props 类型
interface MainLayoutProps {
  children: ReactNode; // 子页面内容
}

function MainLayout({ children }: MainLayoutProps) {
  const navigate = useNavigate();
  const location = useLocation();
  const collapsed = useAppStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useAppStore((state) => state.toggleSidebar);
  const currentProject = useAppStore((state) => state.currentProject);
  const setCurrentProject = useAppStore((state) => state.setCurrentProject);
  const resetPhotoStore = usePhotoStore((state) => state.reset);

  // 初始化人脸分类事件监听（全局只需一次）
  useEffect(() => {
    initFaceEventListeners();
  }, []);

  // 侧边栏菜单项配置
  // 每个 item 对应一个路由页面
  const menuItems = [
    {
      key: "/",
      icon: <PictureOutlined />,
      label: "图库",
    },
    {
      key: "/import",
      icon: <ImportOutlined />,
      label: "导入",
    },
    {
      key: "/timeline",
      icon: <ClockCircleOutlined />,
      label: "时间线",
    },
    {
      key: "/people",
      icon: <TeamOutlined />,
      label: "人物",
    },
    {
      key: "/settings",
      icon: <SettingOutlined />,
      label: "设置",
    },
  ];

  return (
    <Layout style={{ minHeight: "100vh", background: colors.bgPage }}>
      {/* 侧边栏 */}
      <Sider
        collapsible
        collapsed={collapsed}
        onCollapse={toggleSidebar}
        theme="dark"
        width={SIDEBAR_WIDTH}
        trigger={null} // 禁用默认触发器，使用自定义按钮
        style={sidebarStyle}
      >
        {/* Logo */}
        <div
          style={{
            height: 64,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            color: colors.primary,
            fontSize: collapsed ? 16 : 20,
            fontWeight: "bold",
            letterSpacing: 2,
          }}
        >
          {collapsed ? "PL" : "PhotoLens"}
        </div>

        {/* 导航菜单 */}
        <Menu
          theme="dark"
          mode="inline"
          selectedKeys={[location.pathname]}
          items={menuItems}
          onClick={({ key }) => navigate(key)}
        />
      </Sider>

      <Layout style={{ background: colors.bgPage }}>
        {/* 顶部栏 */}
        <Header style={headerStyle}>
          <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
            <div
              onClick={toggleSidebar}
              style={{ cursor: "pointer", fontSize: 18, color: colors.textPrimary }}
            >
              {collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
            </div>
            {currentProject && (
              <Tag
                icon={<FolderOutlined />}
                color="magenta"
                style={{ fontSize: 13, padding: "2px 10px", margin: 0 }}
              >
                {currentProject.name}
              </Tag>
            )}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <span style={{ fontSize: 12, color: colors.textMuted }}>PhotoLens</span>
            {currentProject && (
              <Tooltip title="关闭项目">
                <LogoutOutlined
                  onClick={() => { resetPhotoStore(); setCurrentProject(null); }}
                  style={{ cursor: "pointer", color: "#888", fontSize: 14 }}
                />
              </Tooltip>
            )}
          </div>
        </Header>

        {/* 内容区域 */}
        <Content style={contentStyle}>
          {children}
        </Content>
      </Layout>
    </Layout>
  );
}

export default MainLayout;
