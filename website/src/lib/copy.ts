export type Language = 'en' | 'zh-CN';

/** Set to true once a release has the files below: the page then offers them in place of the build from source. */
export const released: boolean = true;

export const repo = 'https://github.com/huacnlee/nsh-setup';
export const sponsors = 'https://github.com/sponsors/huacnlee';
export const releases = `${repo}/releases`;
export const downloads = [
  { system: 'Windows', processor: 'x86_64', file: 'nsh-setup-windows-x86_64.zip' },
  { system: 'Linux', processor: 'x86_64', file: 'nsh-setup-linux-x86_64.tar.gz' },
  { system: 'macOS', processor: 'Apple silicon', file: 'nsh-setup-macos-aarch64.tar.gz' },
];
export const checksums = 'SHA256SUMS';

export const site = 'https://huacnlee.github.io/nsh-setup';
export const installers = [
  { id: 'install-ps1', system: 'Windows, PowerShell', command: `irm ${site}/install.ps1 | iex` },
  { id: 'install-sh', system: 'Linux, macOS, bash', command: `curl -fsSL ${site}/install.sh | bash` },
];

export const parameters = '/Odist /DMyAppVersion=1.2.0 my-app.iss';
export const compilers = { inno: '"C:\\Program Files (x86)\\Inno Setup 6\\ISCC.exe"', nsh: 'C:\\nsh-setup\\ISCC.exe' };
export const silent = 'my-app-setup.exe /VERYSILENT /DIR="C:\\Apps\\My App" /LOG="install.log"';
export const compile = 'ISCC my-app.iss';
export const ci = `curl -fsSL ${site}/install.sh | bash
export PATH="$HOME/.local/bin:$PATH"
ISCC /Qp /Odist "/DMyAppVersion=$VERSION" my-app.iss`;
export const nshPackage = 'nsh package --target windows';
export const script = `[Setup]
AppName=My App
AppVersion=1.0
DefaultDirName={autopf}\\My App
OutputBaseFilename=my-app-setup
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "MyApp.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\\My App"; Filename: "{app}\\MyApp.exe"

[Run]
Filename: "{app}\\MyApp.exe"; \\
  Description: "Start My App"; Flags: postinstall nowait skipifsilent`;

export const themeScript = `[Setup]
WizardStyle=modern dynamic
WizardStyleFile=theme.json`;
export const theme = `{
  "cssVars": {
    "theme": { "radius": "14px" },
    "light": {
      "primary": "#116329",
      "primary-foreground": "#ffffff",
      "ring": "#116329"
    },
    "dark": {
      "primary": "#3fb950",
      "primary-foreground": "#0d1117",
      "ring": "#3fb950"
    }
  }
}`;

// In texts, `code` is between backticks.
const en = {
  title: 'Modern Windows installers from your Inno Setup script',
  description: 'NSH Setup builds Windows installers from Inno Setup scripts, on Windows, Linux and macOS. Keep your .iss file and your build command, and replace only the compiler.',
  skip: 'Skip to content', nav: 'On this page', site: 'Site', language: 'Language', theme: 'Dark mode', home: 'NSH Setup home',
  copy: 'Copy', copied: 'Copied', copyFailed: 'Could not copy. Select the text instead.',

  headline: ['Keep your Inno Setup script.', 'Replace the compiler.'],
  lead: 'NSH Setup builds Windows installers from the `.iss` file you already have. The wizard asks the same questions in the same order, in new windows that can have the style of your app.',
  warning: released ? 'NSH Setup is new.' : 'Not ready for your users yet.',
  warningUnreleased: 'NSH Setup is in development and has no release. On real Windows, only a small installer has been tested so far, the rest in Wine.',
  warningReleased: 'On real Windows, only a small installer has been tested so far, the rest in Wine. Try your installer on the versions of Windows that you support before you ship it.',
  statement: 'The pages, the keys and the `[Code]` of your script work as they did.', statementMore: 'What changes is the program that compiles it, and how the windows look.',
  before: 'With Inno Setup', after: 'With NSH Setup', same: 'The same parameters and the same script', swapLabel: 'the command with NSH Setup',
  build: 'Build from source', download: 'Download', github: 'GitHub', systems: 'For Windows, Linux and macOS',

  wizardNav: 'The wizard',
  wizardTitle: 'The wizard your users know, drawn anew',
  wizardBody: 'Pages, buttons, texts and keyboard shortcuts are those of Inno Setup. The windows are drawn by [Native Shell](https://nsh.dev): sharp on every display. With `WizardStyle=modern dynamic`, they follow the light or dark mode of Windows.',
  light: 'Light', dark: 'Dark',
  welcomeAlt: 'The welcome page, with the picture of the installer above the heading',
  sharedAlt: 'Keep your Inno Setup script. Replace the compiler. Beside it, the welcome page of an installer.',
  installingAlt: 'The page that shows the progress of the installation',
  folderAlt: 'The page that selects the folder of the app', componentsAlt: 'The page that selects components, with a list of check boxes and their sizes',
  wizardNote: 'Two pages of a sample installer, with the window buttons of Windows. The pictures were taken on macOS: on Windows, the text is in Segoe UI.',

  styleNav: 'Your own style',
  styleTitle: 'Your own style',
  styleBody: 'Give the wizard the colors, corners and font of your app with a theme of [nsh-ui](https://ui.nsh.dev). Name only what you change. The installer and the uninstaller both use it.',
  styleChoice: 'Style of the wizard', styleDefault: 'Default', styleThemed: ', with the theme of Paperboat', stylePlain: ', in the default style',
  styleNote: `Inno Setup takes only \`.vsf\` files there. If your script also has to compile with it, put the line in a condition, [as the README shows](${repo}#your-own-style).`,

  switchNav: 'Switching',
  switchTitle: 'What stays the same when you switch',
  keeps: [
    ['Your script', 'Sections, the preprocessor and `.isl` language files work as in Inno Setup 7. So does `[Code]`, with its pages and forms.'],
    ['Your build', '`ISCC` takes the same parameters and returns the same exit codes.'],
    ['Your deployments', '`/SILENT`, `/VERYSILENT`, `/TASKS`, `/LOADINF` and the other parameters of the installer are the same.'],
  ],
  silentLabel: 'A silent install, as before',

  firstNav: 'First installer',
  firstTitle: 'Your first installer',
  firstBody: 'No script yet? Save this next to `MyApp.exe`.',
  firstCompile: 'Then compile it. The installer is in `Output`.',
  firstCompileLabel: 'Compile the script',
  firstHelp: 'The [help of Inno Setup](https://jrsoftware.org/ishelp/) describes everything else that a script can do.',

  machinesNav: 'Linux, macOS and CI',
  machinesTitle: 'Build it where you build the rest',
  machinesBody: 'The compiler runs on Windows, Linux and macOS, without Wine. A Linux runner of your CI can make the installer for Windows.',
  machinesLabel: 'A build step on Linux or macOS',
  machines: [
    'A script that failed to compile ends with exit code 2, and wrong parameters with 1, so the step fails when it should.',
    'Your `SignTool` command runs on the build machine, so `osslsigncode` works for signing on Linux.',
    'File names in the script are found even if their upper and lower case differ.',
    'What needs Windows during the build, such as `ReadReg` or running an `.exe` with `Exec`, is an error on other systems.',
  ],

  nshNav: 'Native Shell apps',
  nshTitle: 'Package a Native Shell app',
  nshBody: '`nsh package` uses the `ISCC` that it finds on your `PATH`. With that of NSH Setup there, one command makes the installer of your app.',
  nshLabel: 'Package the app',

  differencesNav: 'Differences',
  differencesTitle: 'Differences from Inno Setup',
  differencesBody: 'What NSH Setup cannot do is an error that names it. It does not skip a part of your script silently.',
  differencesHead: ['Subject', 'Inno Setup', 'NSH Setup'],
  differences: [
    ['Build on', 'Windows', 'Windows, Linux and macOS'],
    ['Installers run on', '32-bit and 64-bit Windows', '64-bit Windows'],
    ['DLLs that `[Code]` can call', '32-bit, or 64-bit with a 64-bit Setup', '64-bit'],
    ['Events in `[Code]`', 'All', 'All'],
    ['Custom styles', '`.vsf` files', '`theme.json`'],
    ['Size of a small installer', '2.3 MB', '4.6 MB'],
  ],
  differencesArchitecture: 'A script that does not set `SetupArchitecture` gets a 32-bit Setup program from Inno Setup. NSH Setup makes a 64-bit one and warns you.',
  differencesMore: `The [design document](${repo}/blob/main/docs/design.md#differences-from-the-original) lists the smaller differences. If your script behaves in another way than with Inno Setup, please [open an issue](${repo}/issues) with the script.`,

  getNav: 'Get NSH Setup',
  getTitle: 'Get NSH Setup',
  sourceBody: 'There is no download yet. To try NSH Setup today, build it from source. You need Rust, the `nsh` command and, on Linux and macOS, `cargo-xwin`.',
  downloadBody: 'The command installs the latest release for your user, checks its checksum, and puts `ISCC` on your `PATH`. Run it again to update. You can also download an archive, unpack it and keep its files together. The programs are not signed.',
  checksums: 'Checksums', allReleases: 'All releases',

  sponsor: 'Sponsor me', sponsorText: 'If NSH Setup is useful to you, please sponsor me.', sponsorButton: 'Sponsor on GitHub',

  contribute: 'Contribute', docs: 'Design document', issues: 'Issues', license: 'MIT license',
};

const zh: typeof en = {
  title: '用你的 Inno Setup 脚本制作现代的 Windows 安装程序',
  description: 'NSH Setup 用 Inno Setup 脚本制作 Windows 安装程序，可在 Windows、Linux 和 macOS 上编译。.iss 文件和编译命令都不用改，只换编译器。',
  skip: '跳到正文', nav: '本页内容', site: '站点', language: '语言', theme: '深色模式', home: 'NSH Setup 首页',
  copy: '复制', copied: '已复制', copyFailed: '复制失败，请手动选中文字。',

  headline: ['保留 Inno Setup 脚本，', '只换编译器。'],
  lead: 'NSH Setup 直接用你现有的 `.iss` 文件制作 Windows 安装程序。向导的问题和顺序都不变，窗口是全新的，还可以换上你的应用的风格。',
  warning: released ? 'NSH Setup 还很新。' : '目前还不能交付给你的用户。',
  warningUnreleased: 'NSH Setup 仍在开发，尚未发布版本。真实的 Windows 上目前只测过一个小型安装程序，其余在 Wine 中测试。',
  warningReleased: '真实 Windows 上目前只测过一个小型安装程序，其余在 Wine 中测试；交付前请在你支持的 Windows 版本上试一遍。',
  statement: '页面、按键和脚本里的 `[Code]` 都和以前一样。', statementMore: '变的是编译它的程序，以及窗口的样子。',
  before: '使用 Inno Setup', after: '使用 NSH Setup', same: '参数和脚本都不变', swapLabel: '使用 NSH Setup 的命令',
  build: '从源码构建', download: '下载', github: 'GitHub', systems: '支持 Windows、Linux 和 macOS',

  wizardNav: '安装向导',
  wizardTitle: '用户熟悉的向导，重新绘制的窗口',
  wizardBody: '页面、按钮、文字和键盘快捷键都与 Inno Setup 相同。窗口由 [Native Shell](https://nsh.dev) 绘制，在各种屏幕上都清晰。设置 `WizardStyle=modern dynamic` 后，会跟随 Windows 的浅色或深色模式。',
  light: '浅色', dark: '深色',
  welcomeAlt: '欢迎页，安装程序的图标在标题上方',
  sharedAlt: '保留 Inno Setup 脚本，只换编译器。旁边是安装程序的欢迎页。',
  installingAlt: '显示安装进度的页面',
  folderAlt: '选择安装文件夹的页面', componentsAlt: '选择组件的页面，列出各组件的复选框和大小',
  wizardNote: '图中是示例安装程序的两个页面，窗口按钮为 Windows 样式。图片在 macOS 上截取，在 Windows 上文字使用 Segoe UI 字体。',

  styleNav: '自己的风格',
  styleTitle: '自己的风格',
  styleBody: '用一份 [nsh-ui](https://ui.nsh.dev) 主题，让向导使用你的应用的颜色、圆角和字体。只需写出要改的部分，安装程序和卸载程序都会使用它。',
  styleChoice: '向导的样式', styleDefault: '默认', styleThemed: '，使用 Paperboat 的主题', stylePlain: '，默认样式',
  styleNote: `Inno Setup 在这里只接受 \`.vsf\` 文件。如果脚本还要用它编译，请给这一行加上条件，[写法见 README](${repo}#your-own-style)（英文）。`,

  switchNav: '迁移',
  switchTitle: '换过来之后，这些都不变',
  keeps: [
    ['脚本', '各个段、预处理器和 `.isl` 语言文件的用法与 Inno Setup 7 相同，`[Code]` 及其页面和窗体也一样。'],
    ['编译命令', '`ISCC` 的参数和退出码都相同。'],
    ['部署方式', '安装程序的 `/SILENT`、`/VERYSILENT`、`/TASKS`、`/LOADINF` 等参数都相同。'],
  ],
  silentLabel: '静默安装，与以前一样',

  firstNav: '第一个安装程序',
  firstTitle: '制作第一个安装程序',
  firstBody: '还没有脚本？把下面的内容保存到 `MyApp.exe` 旁边。',
  firstCompile: '然后编译。安装程序会出现在 `Output` 目录。',
  firstCompileLabel: '编译脚本',
  firstHelp: '脚本的其他用法见 [Inno Setup 的帮助](https://jrsoftware.org/ishelp/)。',

  machinesNav: 'Linux、macOS 和 CI',
  machinesTitle: '在你平时构建的机器上编译',
  machinesBody: '编译器可在 Windows、Linux 和 macOS 上运行，不需要 Wine。CI 用 Linux 机器就能制作 Windows 安装程序。',
  machinesLabel: 'Linux 或 macOS 上的构建步骤',
  machines: [
    '脚本编译失败时退出码为 2，参数错误时为 1，所以构建步骤会正确地报告失败。',
    '`SignTool` 命令在构建机器上运行，所以在 Linux 上可以用 `osslsigncode` 签名。',
    '脚本里的文件名与实际文件大小写不同时，也能找到文件。',
    '编译时需要 Windows 的功能，例如 `ReadReg` 或用 `Exec` 运行 `.exe`，在其他系统上会报错。',
  ],

  nshNav: 'Native Shell 应用',
  nshTitle: '打包 Native Shell 应用',
  nshBody: '`nsh package` 使用 `PATH` 中的 `ISCC`。把 NSH Setup 的 `ISCC` 放进 `PATH`，一条命令就能生成应用的安装程序。',
  nshLabel: '打包应用',

  differencesNav: '差异',
  differencesTitle: '与 Inno Setup 的差异',
  differencesBody: 'NSH Setup 做不到的功能会报错，并指出是哪一项，不会悄悄跳过脚本的内容。',
  differencesHead: ['项目', 'Inno Setup', 'NSH Setup'],
  differences: [
    ['编译环境', 'Windows', 'Windows、Linux 和 macOS'],
    ['安装程序可运行于', '32 位和 64 位 Windows', '64 位 Windows'],
    ['`[Code]` 可调用的 DLL', '32 位；使用 64 位 Setup 时为 64 位', '64 位'],
    ['`[Code]` 中的事件', '全部', '全部'],
    ['自定义样式', '`.vsf` 文件', '`theme.json`'],
    ['小型安装程序的大小', '2.3 MB', '4.6 MB'],
  ],
  differencesArchitecture: '脚本没有设置 `SetupArchitecture` 时，Inno Setup 会生成 32 位的 Setup 程序，NSH Setup 则生成 64 位的，并给出警告。',
  differencesMore: `较小的差异见[设计文档](${repo}/blob/main/docs/design.md#differences-from-the-original)（英文）。如果你的脚本表现与 Inno Setup 不同，请附上脚本[提交 issue](${repo}/issues)。`,

  getNav: '获取 NSH Setup',
  getTitle: '获取 NSH Setup',
  sourceBody: '目前还没有可下载的版本。想现在试用，可以从源码构建。你需要 Rust、`nsh` 命令，在 Linux 和 macOS 上还需要 `cargo-xwin`。',
  downloadBody: '命令会为当前用户安装最新版本、核对校验和，并让 `ISCC` 可以直接运行；再次执行即可更新。也可以下载压缩包，解压后保持文件在同一目录。这些程序没有签名。',
  checksums: '校验和', allReleases: '所有版本',

  sponsor: '赞助我', sponsorText: '如果 NSH Setup 对你有用，欢迎赞助我。', sponsorButton: '在 GitHub 上赞助',

  contribute: '参与贡献', docs: '设计文档', issues: 'Issues', license: 'MIT 许可证',
};

export const copy: Record<Language, typeof en> = { en, 'zh-CN': zh };
