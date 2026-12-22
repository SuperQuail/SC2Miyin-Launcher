import { editorTabs } from "../views/campaigns/editorTabs";

/** 按页面独立引导。入口缺失时只显示示意，不把高亮移到无关的按钮。 */
export type GuideId = "campaigns" | "manage" | "editor" | "catalog" | "hotkeys";

export type GuideStep = {
  title: string;
  text: string;
  targets: string[];
  example: string;
};

const campaignTab = '[data-guide="campaign-hotkeys"]';

export const guides: Record<GuideId, { name: string; steps: GuideStep[] }> = {
  campaigns: {
    name: "导入 Mod",
    steps: [
      {
        title: "从压缩包导入",
        text: "确认游戏目录后选择 Mod 压缩包，也可以直接拖入窗口。在预检页核对所属战役和版本，确认后安装。",
        targets: ['[data-guide="import-archive"]', ".campaigns-page .section-head__actions .btn-primary"],
        example: "从压缩包导入",
      },
      {
        title: "从文件夹导入",
        text: "包已解压时，选择包含 Mod 内容的文件夹。两种导入方式任选其一。",
        targets: ['[data-guide="import-folder"]', ".campaigns-page .section-head__actions .btn-outline:has(+ .btn-primary)"],
        example: "从文件夹导入",
      },
    ],
  },
  manage: {
    name: "选择与启用 Mod",
    steps: [
      {
        title: "选择 Mod",
        text: "点击卡片选择 Mod。核对名称和版本后，再启用或管理选中的 Mod。",
        targets: [], // 使用与 guideMod 对应的实际选中卡片。
        example: "已选中 · 我的 Mod",
      },
      {
        title: "启用选中的 Mod",
        text: "退出游戏后，点击启用按钮，核对预览并确认。已启用的 Mod 无需重复启用。",
        targets: ['[data-guide="activate-mod"]'],
        example: "启用",
      },
      {
        title: "管理此 Mod",
        text: "首次打开「管理此 Mod」会逐页介绍基本信息、补丁管理、版本管理、说明与指令和文件详情。普通补丁只对当前 Mod 生效，作者说明和游戏指令也在这里查看。",
        targets: ['[data-guide="manage-mod"]'],
        example: "管理此 Mod",
      },
    ],
  },
  editor: {
    name: "管理此 Mod",
    steps: editorTabs.map(({ id, ...step }) => ({ ...step, targets: ['[data-guide="editor-' + id + '"]'] })),
  },
  catalog: {
    name: "战役库",
    steps: [
      {
        title: "按分类浏览",
        text: "在左栏切换种族、作者或系列，再选择分类。分类旁的数字是符合条件的版本数。",
        targets: [".atlas-glass .choice"],
        example: "种族　／　作者　／　系列",
      },
      {
        title: "搜索全部战役",
        text: "按 Ctrl + F 或点击搜索框，输入作品名、作者、版本或玩法。每次输入都会搜索全库。",
        targets: [".atlas-search"],
        example: "搜索战役",
      },
      {
        title: "选择版本",
        text: "点击带有版本数的战役名称，展开后选择具体版本。详情和资源入口会随所选版本切换。",
        targets: [".atlas-row[aria-expanded=true]", ".atlas-row[aria-expanded]"],
        example: "战役名称　2 版 ▾",
      },
      {
        title: "观看实况与下载",
        text: "核对版本后点击资源按钮下载。有提取码时，可用旁边的复制图标。有配套视频的版本还可点击「观看实况」。",
        targets: [".atlas-links"],
        example: "下载资源　／　观看实况",
      },
    ],
  },
  hotkeys: {
    name: "快捷键设置",
    steps: [
      {
        title: "选定游戏热键档",
        text: "先核对账号与热键档。「游戏档案」可查看各档案。没有可选档案时，先在游戏内保存自定义热键，再点击「刷新」。",
        targets: ['.hotkeys [aria-label="游戏热键档"]'],
        example: "游戏档案　／　热键档",
      },
      {
        title: "编辑命令",
        text: "选择种族、单位和命令，在「命令编辑」中点击已有按键或添加按键，按下新的组合键。按 Esc 可取消录制。",
        targets: [".hotkeys .ct__editor-panel"],
        example: "命令编辑　／　添加按键",
      },
      {
        title: "检查冲突",
        text: "分类栏显示当前冲突数。战役命令卡出现冲突时，点击「战役冲突」查看列表，再点击命令定位到对应按键。",
        targets: [".hotkeys__conflict", ".ct__tools .btn:first-child"],
        example: "战役冲突　2",
      },
      {
        title: "智能解决与网格键位",
        text: "在上方选择已安装的战役，打开「设置战役专有快捷键」。「智能解决」可调整冲突键，「网格键位」按命令卡位置排键。预览后应用到草稿。",
        targets: [".ct__tools", campaignTab],
        example: "智能解决　／　网格键位",
      },
      {
        title: "保存与恢复备份",
        text: "保存战役改键前会自动备份。「恢复上次保存」会还原该账号上次在弥音保存前的整份热键档，包括全局和其他战役的按键。",
        targets: [".ct__tools .btn:last-child"],
        example: "恢复上次保存",
      },
    ],
  },
};
