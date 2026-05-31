/**
 * PhotoLens 根组件
 *
 * 路由结构：
 * - 无项目时 → 显示项目选择页面
 * - 有项目时 → 显示正常布局（侧边栏 + 内容区）
 *
 * 项目制设计：类似 VS Code，打开文件夹即项目
 */

import { BrowserRouter, Routes, Route } from "react-router-dom";
import { ConfigProvider, theme } from "antd";
import zhCN from "antd/locale/zh_CN";
import MainLayout from "./components/Layout/MainLayout";
import GalleryPage from "./pages/Gallery/GalleryPage";
import ImportPage from "./pages/Import/ImportPage";
import TimelinePage from "./pages/Timeline/TimelinePage";
import PeoplePage from "./pages/People/PeoplePage";
import SettingsPage from "./pages/Settings/SettingsPage";
import ProjectPage from "./pages/Project/ProjectPage";
import { useAppStore } from "./stores/appStore";
import { colors, pageContainerStyle } from "./styles/theme";

function App() {
  const currentTheme = useAppStore((state) => state.theme);
  const currentProject = useAppStore((state) => state.currentProject);

  // Ant Design 主题配置
  const antTheme = {
    algorithm:
      currentTheme === "light"
        ? theme.defaultAlgorithm
        : theme.darkAlgorithm,
    token: {
      colorPrimary: colors.primary,
      colorBgContainer: colors.bgCard,
      colorBgElevated: colors.bgCard,
      colorBorder: colors.border,
      colorText: colors.textPrimary,
      colorTextSecondary: colors.textSecondary,
      borderRadius: 8,
      fontFamily: "'DM Sans', -apple-system, BlinkMacSystemFont, sans-serif",
    },
  };

  return (
    <ConfigProvider locale={zhCN} theme={antTheme}>
      <BrowserRouter>
        {/* 未打开项目 → 显示项目选择页面 */}
        {!currentProject ? (
          <div style={pageContainerStyle}>
            <ProjectPage />
          </div>
        ) : (
          /* 已打开项目 → 显示正常布局 */
          <MainLayout>
            <Routes>
              <Route path="/" element={<GalleryPage />} />
              <Route path="/import" element={<ImportPage />} />
              <Route path="/timeline" element={<TimelinePage />} />
              <Route path="/people" element={<PeoplePage />} />
              <Route path="/settings" element={<SettingsPage />} />
            </Routes>
          </MainLayout>
        )}
      </BrowserRouter>
    </ConfigProvider>
  );
}

export default App;
