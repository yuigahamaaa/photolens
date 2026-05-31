import { ReactNode, useEffect } from "react";
import { Layout, Menu, Tooltip } from "antd";
import {
  PictureOutlined,
  ImportOutlined,
  ClockCircleOutlined,
  TeamOutlined,
  SettingOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  FolderOpenOutlined,
  LogoutOutlined,
} from "@ant-design/icons";
import { useNavigate, useLocation } from "react-router-dom";
import { useAppStore } from "../../stores/appStore";
import { usePhotoStore } from "../../stores/photoStore";
import { colors, sidebarStyle, headerStyle, contentStyle } from "../../styles/theme";
import { SIDEBAR_WIDTH } from "../../constants";
import { initFaceEventListeners } from "../../stores/faceStore";

const { Sider, Content, Header } = Layout;

interface MainLayoutProps {
  children: ReactNode;
}

function MainLayout({ children }: MainLayoutProps) {
  const navigate = useNavigate();
  const location = useLocation();
  const collapsed = useAppStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useAppStore((state) => state.toggleSidebar);
  const currentProject = useAppStore((state) => state.currentProject);
  const setCurrentProject = useAppStore((state) => state.setCurrentProject);
  const resetPhotoStore = usePhotoStore((state) => state.reset);

  useEffect(() => {
    initFaceEventListeners();
  }, []);

  const menuItems = [
    { key: "/", icon: <PictureOutlined />, label: "图库" },
    { key: "/import", icon: <ImportOutlined />, label: "导入" },
    { key: "/timeline", icon: <ClockCircleOutlined />, label: "时间线" },
    { key: "/people", icon: <TeamOutlined />, label: "人物" },
    { key: "/settings", icon: <SettingOutlined />, label: "设置" },
  ];

  return (
    <Layout style={{ height: "100%", background: colors.bgPage }}>
      <Sider
        collapsible
        collapsed={collapsed}
        onCollapse={toggleSidebar}
        theme="dark"
        width={SIDEBAR_WIDTH}
        trigger={null}
        style={sidebarStyle}
      >
        <div
          style={{
            height: 52,
            display: "flex",
            alignItems: "center",
            justifyContent: collapsed ? "center" : "flex-start",
            paddingLeft: collapsed ? 0 : 18,
            color: colors.primary,
            fontSize: collapsed ? 14 : 15,
            fontWeight: 600,
            letterSpacing: collapsed ? 1 : 3,
            fontFamily: "'DM Mono', 'DM Sans', monospace",
            borderBottom: `1px solid ${colors.border}`,
            marginBottom: 4,
            textTransform: "uppercase",
          }}
        >
          {collapsed ? "PL" : "PhotoLens"}
        </div>

        <Menu
          theme="dark"
          mode="inline"
          selectedKeys={[location.pathname]}
          items={menuItems}
          onClick={({ key }) => navigate(key)}
        />
      </Sider>

      <Layout style={{ background: colors.bgPage }}>
        <Header style={headerStyle}>
          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <div
              onClick={toggleSidebar}
              style={{ cursor: "pointer", fontSize: 16, color: colors.textSecondary, transition: "color 0.2s" }}
              onMouseEnter={(e) => (e.currentTarget.style.color = colors.textPrimary)}
              onMouseLeave={(e) => (e.currentTarget.style.color = colors.textSecondary)}
            >
              {collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
            </div>
            {currentProject && (
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  fontSize: 13,
                  color: colors.textSecondary,
                }}
              >
                <FolderOpenOutlined style={{ fontSize: 12, color: colors.primary }} />
                <span>{currentProject.name}</span>
              </div>
            )}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span
              style={{
                fontSize: 11,
                color: colors.textMuted,
                fontFamily: "'DM Mono', monospace",
                letterSpacing: 1,
              }}
            >
              PHOTOLENS
            </span>
            {currentProject && (
              <Tooltip title="关闭项目">
                <LogoutOutlined
                  onClick={() => { resetPhotoStore(); setCurrentProject(null); }}
                  style={{ cursor: "pointer", color: colors.textMuted, fontSize: 13, transition: "color 0.2s" }}
                  onMouseEnter={(e) => (e.currentTarget.style.color = colors.error)}
                  onMouseLeave={(e) => (e.currentTarget.style.color = colors.textMuted)}
                />
              </Tooltip>
            )}
          </div>
        </Header>

        <Content style={contentStyle}>
          {children}
        </Content>
      </Layout>
    </Layout>
  );
}

export default MainLayout;
