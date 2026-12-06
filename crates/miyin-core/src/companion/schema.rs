//! companion v1 的作者包结构；旧扁平 command/url/health 字段不再接受。

use serde::{Deserialize, Serialize};

/// `metadata.json` 中的 `miyin.companion` 指针。
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionExtension {
    /// 面板契约版本，目前只支持 1。
    #[serde(default)]
    pub version: u32,
    /// 清单相对版本目录的路径；缺省 `package.json`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
    /// 静态预检发现的问题；有值时禁止启动面板。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 包清单声明的 exe 式启动器（相对版本目录）；由导入预检回填。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    /// 托管窗口标题；缺省用版本名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// 主按钮行为：custom-launcher 表示「启动」直接打开这个启动器。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    /// 包清单里有没有 web 面板（panel 块）；导入预检回填。None = 老索引，按有面板处理。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<bool>,
}

impl CompanionExtension {
    /// 清单路径；缺省为版本目录下的 `package.json`。
    pub fn manifest_path(&self) -> String {
        self.manifest
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("package.json")
            .replace('\\', "/")
    }

    /// 契约版本是否受支持。
    pub fn supported_version(&self) -> bool {
        self.version == crate::companion::MIYIN_COMPANION_VERSION
    }
}

/// 作者包清单。所有相对路径都以版本目录（包根）为基准。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionManifest {
    /// 要铺进游戏目录的内容。
    pub content: CompanionContent,
    /// 面板启动器文件。
    pub launcher: CompanionLauncher,
    /// 面板进程与就绪检查；只有 exe 式启动器时可以整块省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<CompanionPanel>,
    /// 可选的捆绑运行时。
    pub runtime: Option<CompanionRuntime>,
    /// 可选的平台要求。
    pub requirements: Option<CompanionRequirements>,
}

/// 内容根；空串表示版本目录本身。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionContent {
    /// 安全相对路径；`.` 与空串规范化为空串。
    pub root: String,
}

/// 面板启动器目录与 UI 构建产物。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionLauncher {
    /// 启动器目录，相对版本目录。
    pub dir: String,
    /// UI 目录，相对版本目录；其下必须有 `index.html`。只有 exe 式启动器时可省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<String>,
    /// exe 式自定义启动器，相对版本目录。有它就能托管到我们的窗口，或独立启动。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    /// 托管窗口的标题；缺省用版本名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// 启动前注入给子进程的环境变量；值里可以用 {sc2} 表示游戏安装目录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<std::collections::BTreeMap<String, String>>,
    /// 启动前要对齐的配置文件（存在就只改声明的键，不存在就新建）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config: Vec<LauncherConfig>,
}

/// 启动前要写进配置文件的一项。INI 风格的 key=value，其它行原样保留。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct LauncherConfig {
    /// 相对版本目录的配置文件路径。
    pub file: String,
    /// 要设置（或覆盖）的键值；值里可以用 {sc2} 表示游戏安装目录。
    #[serde(default)]
    pub set: std::collections::BTreeMap<String, String>,
}

/// 面板进程定义。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionPanel {
    /// argv 数组；第一项是程序，不能是 shell。
    pub command: Vec<String>,
    /// 工作目录，相对版本目录；缺省为版本目录。
    pub cwd: Option<String>,
    /// 面板地址，只允许 `http://127.0.0.1:<port>`，可含 `{port}`。
    pub url: String,
    /// 健康检查。
    pub health: CompanionHealth,
    /// 就绪超时（毫秒）；缺省 45000，使用时限制在 500–120000。
    pub ready_timeout_ms: Option<u64>,
}

/// 健康检查；响应体必须是 JSON，并包含 `expect` 指定的对象子集。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionHealth {
    /// 相对面板地址的路径，必须以 `/` 开头，不能含 CR/LF。
    pub path: String,
    /// 响应正文必须包含的 JSON 对象。
    pub expect: serde_json::Value,
}

/// 捆绑运行时说明。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionRuntime {
    /// 运行时类型；v1 只支持 `portable-python`。
    pub kind: String,
    /// 运行时目录，相对版本目录。
    pub root: String,
    /// 是否必须随包提供。
    pub required: bool,
}

/// 平台与网络要求。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompanionRequirements {
    /// 允许的操作系统；空数组表示不限。
    pub os: Vec<String>,
    /// 允许的架构；空数组表示不限。
    pub arch: Vec<String>,
    /// 星际争霸 II 最低版本。
    pub sc2_min_version: Option<String>,
    /// 是否需要网络。
    pub network: Option<bool>,
}
