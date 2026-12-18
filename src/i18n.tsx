import { createContext, useContext, useEffect, useState, type ReactNode } from 'react'
import type { Advice, AdviceLevel, RadarKind } from './api'

export type Lang = 'zh' | 'en'

const STORAGE_KEY = 'sift.lang'

function initialLang(): Lang {
  try {
    return localStorage.getItem(STORAGE_KEY) === 'en' ? 'en' : 'zh'
  } catch {
    return 'zh'
  }
}

const zh = {
  brandTag: '磁盘空间分析',
  tabs: {
    analysis: '磁盘分析',
    radar: '大文件雷达',
    clean: '安全清理',
  },
  adminProtected: '管理员 · 系统文件保护中',
  adminProtectedTitle: '系统保护仍然启用。回收操作由 Windows 确认。',
  restartAdmin: '以管理员重启开启极速秒扫',
  restartAdminTitle: 'Windows 将请求授权。重启后须手动选择本地 NTFS 磁盘，系统文件保护仍然启用。',
  aiSettings: 'AI 设置',
  aiSettingsTitle: '配置可选 AI 识别',
  chooseFolder: '选择文件夹',
  switchLight: '切换浅色模式',
  switchDark: '切换深色模式',
  switchLangLabel: 'Switch to English',
  switchLangText: 'EN',
  nativeOnly: '请通过 Sift 桌面应用打开。浏览器中无法访问本机磁盘。',
  closeNotice: '关闭提示',
  scanCancelled: '扫描已取消',
  recycledNotice: '已移入回收站。回收站仍占用磁盘空间。',
  recycleRefreshError: '项目已回收，但未能刷新视图。请重新扫描。',

  // Overview
  diskOverview: '磁盘概览',
  totalCapacity: '总可用空间',
  totalCapacityAria: '总容量',
  usedPrefix: '已用',
  usagePrefix: '使用率',
  localDrives: '本地磁盘',
  refresh: '刷新',
  readingDisks: '正在读取磁盘…',
  noDisks: '没有发现可用磁盘，请选择一个本地文件夹。',
  scanDriveAria: (name: string, mount: string) => `扫描 ${name} ${mount}`,
  driveMft: 'MFT 极速 · 系统文件保护中',
  driveScanOnly: '仅扫描',
  driveLocal: '本地卷',
  scanAction: '扫描',
  freeSuffix: ' 可用',
  totalOf: (s: string) => `共 ${s}`,
  driveUsageAria: '磁盘使用率',
  overviewAdminHint:
    '管理员模式支持常规回收，系统核心与敏感目录受保护。选择 NTFS 磁盘可试用 MFT 极速扫描；文件夹与不支持的卷使用多线程遍历。',
  overviewUserHint: '扫描只读，文件内容不会上传。选择磁盘或文件夹即可开始。',

  // Scanning
  livePreview: '实时预览 · 顶层目录与文件',
  liveMapAria: '扫描中顶层空间分布预览',
  otherSmallFiles: '其他小文件',
  cancelling: '正在取消…',
  organizing: '正在整理结果…',
  readingMft: '正在读取 NTFS 索引…',
  scanning: '正在扫描…',
  filesScanned: '已扫描文件',
  logicalSize: '逻辑大小',
  skippedCount: '已跳过',
  cancelScan: '取消扫描',

  // Results
  pathAria: '路径',
  homeAria: '磁盘概览',
  rescan: '重新扫描',
  rescanTitle: '重新扫描所选根目录',
  spaceDist: '空间分布',
  filesUnit: '个文件',
  logicalSizeTitle: '按文件逻辑大小统计；硬链接、压缩、稀疏文件可能导致与实际磁盘占用不同。',
  mftLabel: 'MFT 极速 · 系统文件保护中',
  fallbackLabel: '已回退至多线程扫描',
  ordinaryLabel: '多线程扫描',
  skippedTitle: '跳过无权限、不可读或重解析点，不计入合计。',
  skippedItems: (n: string) => `已跳过 ${n} 项`,
  scanElapsed: (d: string) => `扫描用时 ${d}`,
  selectHint: '从右侧选择项目，或点击色块进入文件夹',
  confirmBeforeAction: '操作前会再次确认',
  revealInExplorer: '资源管理器定位',
  moveToRecycleBin: '移入回收站',
  moveToRecycleBinTitle: '仅移入回收站，不永久删除',

  // Treemap
  emptyZero: '当前项目的逻辑大小均为零',
  emptyUnreadable: '没有可读取的项目',
  emptyFolder: '此文件夹为空',
  treemapAria: '空间色块图',
  otherSmallItems: (n: string) => `其他小文件 · ${n} 项`,
  openPrefix: '进入 ',
  selectPrefix: '选择 ',

  // RankList
  sizeRanking: '大小排行',
  totalItems: (n: string) => `共 ${n} 项`,
  matchedItems: (n: number) => `本页命中 ${n} 项`,
  filterByAdviceAria: '按建议筛选本页',
  all: '全部',
  protectedLabel: '受保护',
  openItemAria: (name: string) => `打开 ${name}`,
  enterFolderTitle: '进入文件夹',
  noItems: '暂无项目',
  noFilteredItems: '本页没有符合该建议的项目',
  prevPage: '上一页',
  nextPage: '下一页',

  // Diagnostics
  diagTrigger: '扫描诊断',
  diagTitle: '扫描诊断明细',
  diagMethod: '扫描方式',
  diagMethodMft: 'MFT 极速 · 系统文件保护中',
  diagMethodFallback: '多线程扫描（MFT 回退）',
  diagMethodOrdinary: '普通多线程扫描',
  diagFallbackReason: '回退原因',
  diagFallbackUnknown: '未记录具体原因',
  diagMftAttempt: 'MFT 尝试',
  diagReadMft: '读取 NTFS 索引',
  diagWalkIndex: '遍历并建索引',
  diagBuildMft: '内存构树汇总',
  diagBuildOrdinary: '目录大小汇总',
  diagFirstScreen: '首屏数据生成',
  diagFootnote: '首屏数据为后端生成耗时，不含界面绘制。',
  unrecorded: '未记录',

  // Radar
  radarTitle: '大文件雷达',
  radarDesc: '查看最近一次扫描中的大文件。筛选结果按大小排序，最多显示 100 项。',
  radarEmptyTitle: '先完成一次扫描',
  radarEmptyDesc: '雷达复用已有数据，不会额外扫描磁盘。',
  goToAnalysis: '前往磁盘分析',
  filterAria: '筛选',
  fileCategory: '文件分类',
  sizeThreshold: '大小门槛',
  noLimit: '不限制',
  radarListAria: '大文件列表',
  filtering: '正在筛选……',
  noMatchingFiles: '没有符合条件的文件。',
  locate: '定位',
  recycleShort: '回收',
  locateAria: (name: string) => `在资源管理器中定位：${name}`,
  recycleAria: (name: string) => `移入回收站：${name}`,
  radarKinds: {
    all: '全部',
    video: '视频',
    archive: '压缩包',
    installer: '安装包与镜像',
    model: '模型与数据',
    other: '其他',
  } as Record<RadarKind, string>,

  // SafeCleanup
  cleanTitle: '安全清理',
  cleanDesc: '候选项目不会自动勾选。常规清理只移入回收站，清空回收站是单独的操作。',
  cleanAdminHint: '管理员模式下系统核心与敏感目录受保护，所有回收操作仍须经过安全校验与 Windows 确认。',
  unrecycledAria: '未回收的项目',
  cleanCandidatesAria: '可回收项目',
  cleanCandidatesTitle: '清理候选',
  cleanCandidatesDesc: '只检查超过 24 小时的临时文件，以及所选工作目录的已知缓存。',
  scanTemp: '扫描临时文件',
  chooseWorkspaceScan: '选择工作目录并扫描',
  cleanSkipped: (n: string) => `已跳过 ${n} 项。`,
  cleanBatchEnded: '清理批次已结束，再次操作前请重新扫描候选。',
  cleanNoCandidates: '此次没有找到清理候选。',
  cleanKindTemp: '临时文件',
  cleanGroupSummary: (label: string, count: number, size: string) => `${label} · ${count} 项 · ${size}`,
  selectItemAria: (name: string) => `选择 ${name}`,
  lastModified: '最后修改：',
  selectedSummary: (count: number, size: string) => `已选 ${count} 项 · ${size}`,
  overLimitWarn: ' · 每批最多 200 项，请取消部分勾选。',
  recycleBin: '回收站',
  binStatsText: (items: string, size: string) => `${items} 项 · ${size}`,
  readingBin: '正在读取回收站……',
  refreshStats: '刷新统计',
  openBin: '打开回收站',
  emptyBin: '清空回收站',
  emptyBinWarn: '清空会永久删除回收站中的项目，包括其他应用移入的内容，请先检查。',
  confirmJunkTitle: '确认移动所选项目',
  confirmBinTitle: '确认永久清空回收站',
  confirmJunkDesc: (count: number, size: string) =>
    `将移动 ${count} 个所选项目（约 ${size}）。不会永久删除，接下来由 Windows 再确认。`,
  confirmBinDesc: '此操作不可撤销。继续后仍须在 Windows 的确认窗口中批准。',
  cancel: '取消',
  confirmMoveBin: '确认移入回收站',
  confirmEmptyBin: '继续，交给 Windows 确认',
  cleanDoneNotice: (count: number, size: string) =>
    `已移入回收站 ${count} 项（${size}）。这不代表已释放磁盘空间。`,
  binRefreshedNotice: '回收站操作后已刷新统计。',

  // FileAdvice
  adviceLabels: {
    safe: '建议可删',
    caution: '按需自定',
    keep: '建议保留',
    unknown: '未知',
  } as Record<AdviceLevel, string>,
  unknownPurpose: '未知用途 · 请打开确认',
  unknownImpact: '无法判断，请先确认用途和是否有备份。',
  lockedPurpose: '受保护的文件或文件夹',
  lockedImpact: '当前无法安全移入回收站。',
  impactPrefix: '删除影响：',
  aiRefNote: 'AI 识别 · 仅供参考',
  askAi: 'AI 识别用途',
  askAiTitle: '按需发送文件元数据，不读取文件内容',
  analyzing: '识别中…',
  analyzed: '已 AI 识别',

  // AiAdvisor
  closeDialog: '关闭弹窗',
  presetOllama: '本地 Ollama',
  presetCustom: '自定义',
  aiSettingsDesc:
    '不配置也能使用离线识别。AI 仅在主动测试连接或确认识别时请求接口。确认识别会发送文件名、脱敏路径等元数据，不会读取或发送文件正文。',
  presetsAria: '接口预设',
  modelNameLabel: 'Model 名称',
  keySavedPlaceholder: '已保存，留空保留原密钥',
  keyOllamaPlaceholder: '本地 Ollama 可以留空',
  modelPlaceholder: '填写服务端实际模型名称',
  aiEndpointNotice: '仅支持 HTTPS 或本机 HTTP。测试连接使用已保存的地址和模型，不发送文件信息。',
  clearConfig: '清空配置',
  testConn: '测试连接',
  saveConfig: '保存配置',
  testPassed: '连接测试通过。未发送任何磁盘信息。',
  configCleared: '已清空配置，AI 已关闭。',
  configSaved: '已在本机保存。识别时仍需确认发送。',
  aiConfirmTitle: 'AI 识别用途',
  aiTargetPrefix: '要识别：',
  aiSendTo: '发送到',
  aiMetadataNote1: '仅发送名称、脱敏路径、大小、文件数、最多 20 个子项名称及后缀体积分布。',
  aiMetadataNote2: '不会读取或发送文件正文。',
  aiMetadataNote3: ' 名称仍可能包含隐私信息。',
  aiDisclaimer: 'AI 建议仅供参考，不改变系统保护，不会自动删除文件。',
  confirmSendAi: '确认发送并识别',
}

const en: typeof zh = {
  brandTag: 'Disk Space Analyzer',
  tabs: {
    analysis: 'Disk Analysis',
    radar: 'Large Files',
    clean: 'Safe Cleanup',
  },
  adminProtected: 'Admin · System Protected',
  adminProtectedTitle: 'System file protection is active. Deletions require Windows confirmation.',
  restartAdmin: 'Restart as Admin (Fast MFT)',
  restartAdminTitle:
    'Windows will prompt for elevation. Select a local NTFS drive after restart; system file protection remains active.',
  aiSettings: 'AI Settings',
  aiSettingsTitle: 'Configure optional AI lookup',
  chooseFolder: 'Choose Folder',
  switchLight: 'Switch to light mode',
  switchDark: 'Switch to dark mode',
  switchLangLabel: '切换为中文',
  switchLangText: '中文',
  nativeOnly: 'Please open Sift as a desktop app. Browsers cannot access local drives.',
  closeNotice: 'Dismiss notice',
  scanCancelled: 'Scan cancelled',
  recycledNotice: 'Moved to Recycle Bin. Items in the Recycle Bin still use disk space.',
  recycleRefreshError: 'Item recycled, but failed to refresh view. Please rescan.',

  // Overview
  diskOverview: 'Disk Overview',
  totalCapacity: 'Total Free Space',
  totalCapacityAria: 'Total capacity',
  usedPrefix: 'Used',
  usagePrefix: 'Usage',
  localDrives: 'Local Drives',
  refresh: 'Refresh',
  readingDisks: 'Reading drives…',
  noDisks: 'No local drives found. Choose a folder to scan.',
  scanDriveAria: (name: string, mount: string) => `Scan ${name} ${mount}`,
  driveMft: 'Fast MFT · Protected',
  driveScanOnly: 'Scan only',
  driveLocal: 'Local volume',
  scanAction: 'Scan',
  freeSuffix: ' free',
  totalOf: (s: string) => `Total ${s}`,
  driveUsageAria: 'Drive usage',
  overviewAdminHint:
    'Admin mode supports recycling non-system items with Windows confirmation. NTFS roots use Fast MFT; folders use multi-threaded scan.',
  overviewUserHint: 'Read-only scan. File contents are never uploaded. Pick a drive or folder to start.',

  // Scanning
  livePreview: 'Live Preview · Top-level Folders & Files',
  liveMapAria: 'Live treemap preview while scanning',
  otherSmallFiles: 'Other small files',
  cancelling: 'Cancelling…',
  organizing: 'Organizing results…',
  readingMft: 'Reading NTFS index…',
  scanning: 'Scanning…',
  filesScanned: 'Files scanned',
  logicalSize: 'Logical size',
  skippedCount: 'Skipped',
  cancelScan: 'Cancel scan',

  // Results
  pathAria: 'Path',
  homeAria: 'Disk Overview',
  rescan: 'Rescan',
  rescanTitle: 'Rescan selected root',
  spaceDist: 'Space Distribution',
  filesUnit: 'files',
  logicalSizeTitle:
    'Calculated by logical file size; hard links, compression, and sparse files may differ from physical disk usage.',
  mftLabel: 'Fast MFT · Protected',
  fallbackLabel: 'Fallback to multi-threaded scan',
  ordinaryLabel: 'Multi-threaded scan',
  skippedTitle: 'Skipped inaccessible items or reparse points; excluded from totals.',
  skippedItems: (n: string) => `${n} skipped`,
  scanElapsed: (d: string) => `Scanned in ${d}`,
  selectHint: 'Select an item on the right, or click a tile to open a folder',
  confirmBeforeAction: 'Confirmation required before action',
  revealInExplorer: 'Reveal in Explorer',
  moveToRecycleBin: 'Move to Recycle Bin',
  moveToRecycleBinTitle: 'Moves to Recycle Bin only, never permanently deletes',

  // Treemap
  emptyZero: 'All items have 0 logical size',
  emptyUnreadable: 'No readable items',
  emptyFolder: 'This folder is empty',
  treemapAria: 'Space treemap',
  otherSmallItems: (n: string) => `Other small files · ${n} items`,
  openPrefix: 'Open ',
  selectPrefix: 'Select ',

  // RankList
  sizeRanking: 'Size Ranking',
  totalItems: (n: string) => `${n} items`,
  matchedItems: (n: number) => `${n} matched on page`,
  filterByAdviceAria: 'Filter page by advice',
  all: 'All',
  protectedLabel: 'Protected',
  openItemAria: (name: string) => `Open ${name}`,
  enterFolderTitle: 'Open folder',
  noItems: 'No items',
  noFilteredItems: 'No items match this filter on this page',
  prevPage: 'Previous page',
  nextPage: 'Next page',

  // Diagnostics
  diagTrigger: 'Diagnostics',
  diagTitle: 'Scan diagnostics details',
  diagMethod: 'Scan engine',
  diagMethodMft: 'Fast MFT · Protected',
  diagMethodFallback: 'Multi-threaded (MFT fallback)',
  diagMethodOrdinary: 'Multi-threaded scan',
  diagFallbackReason: 'Fallback reason',
  diagFallbackUnknown: 'No reason recorded',
  diagMftAttempt: 'MFT attempt',
  diagReadMft: 'Read NTFS index',
  diagWalkIndex: 'Walk & index',
  diagBuildMft: 'Build tree & summarize',
  diagBuildOrdinary: 'Summarize sizes',
  diagFirstScreen: 'First screen payload',
  diagFootnote: 'Backend generation time only, excluding UI paint.',
  unrecorded: 'N/A',

  // Radar
  radarTitle: 'Large File Radar',
  radarDesc: 'Top 100 largest files from your latest scan, sorted by size.',
  radarEmptyTitle: 'Run a scan first',
  radarEmptyDesc: 'Radar reuses existing scan data without rescanning the disk.',
  goToAnalysis: 'Go to Disk Analysis',
  filterAria: 'Filters',
  fileCategory: 'Category',
  sizeThreshold: 'Min size',
  noLimit: 'Any size',
  radarListAria: 'Large file list',
  filtering: 'Filtering…',
  noMatchingFiles: 'No matching files found.',
  locate: 'Reveal',
  recycleShort: 'Recycle',
  locateAria: (name: string) => `Reveal in Explorer: ${name}`,
  recycleAria: (name: string) => `Move to Recycle Bin: ${name}`,
  radarKinds: {
    all: 'All',
    video: 'Video',
    archive: 'Archive',
    installer: 'Installer & Image',
    model: 'AI Models & Data',
    other: 'Other',
  } as Record<RadarKind, string>,

  // SafeCleanup
  cleanTitle: 'Safe Cleanup',
  cleanDesc:
    'Nothing is auto-selected. Standard cleanup moves items to the Recycle Bin; emptying it is a separate action.',
  cleanAdminHint:
    'System and sensitive folders remain locked in Admin mode. All actions require safety checks and Windows confirmation.',
  unrecycledAria: 'Items not recycled',
  cleanCandidatesAria: 'Cleanup candidates',
  cleanCandidatesTitle: 'Cleanup Candidates',
  cleanCandidatesDesc: 'Scans >24h user temp files and known dev caches in a chosen workspace.',
  scanTemp: 'Scan Temp Files',
  chooseWorkspaceScan: 'Choose Workspace & Scan',
  cleanSkipped: (n: string) => `${n} skipped.`,
  cleanBatchEnded: 'Cleanup batch finished. Rescan before running another batch.',
  cleanNoCandidates: 'No cleanup candidates found.',
  cleanKindTemp: 'Temp Files',
  cleanGroupSummary: (label: string, count: number, size: string) => `${label} · ${count} items · ${size}`,
  selectItemAria: (name: string) => `Select ${name}`,
  lastModified: 'Modified: ',
  selectedSummary: (count: number, size: string) => `${count} selected · ${size}`,
  overLimitWarn: ' · Max 200 items per batch; please uncheck some.',
  recycleBin: 'Recycle Bin',
  binStatsText: (items: string, size: string) => `${items} items · ${size}`,
  readingBin: 'Reading Recycle Bin…',
  refreshStats: 'Refresh',
  openBin: 'Open Recycle Bin',
  emptyBin: 'Empty Recycle Bin',
  emptyBinWarn:
    'Emptying permanently deletes everything in the Recycle Bin, including items from other apps.',
  confirmJunkTitle: 'Confirm Move to Recycle Bin',
  confirmBinTitle: 'Confirm Empty Recycle Bin',
  confirmJunkDesc: (count: number, size: string) =>
    `Move ${count} selected item(s) (~${size}) to the Recycle Bin. Windows will ask for confirmation next.`,
  confirmBinDesc: 'This cannot be undone. Windows will show a final confirmation dialog.',
  cancel: 'Cancel',
  confirmMoveBin: 'Move to Recycle Bin',
  confirmEmptyBin: 'Continue to Windows prompt',
  cleanDoneNotice: (count: number, size: string) =>
    `Moved ${count} item(s) (${size}) to Recycle Bin. Empty Recycle Bin to free disk space.`,
  binRefreshedNotice: 'Recycle Bin stats refreshed.',

  // FileAdvice
  adviceLabels: {
    safe: 'Safe',
    caution: 'Review',
    keep: 'Keep',
    unknown: 'Unknown',
  } as Record<AdviceLevel, string>,
  unknownPurpose: 'Unknown · Open to verify',
  unknownImpact: 'Cannot determine automatically. Verify contents and backups first.',
  lockedPurpose: 'Protected file or folder',
  lockedImpact: 'Cannot be safely moved to the Recycle Bin.',
  impactPrefix: 'Impact: ',
  aiRefNote: 'AI lookup · For reference only',
  askAi: 'Ask AI',
  askAiTitle: 'Send metadata only on click; never reads file contents',
  analyzing: 'Analyzing…',
  analyzed: 'Analyzed',

  // AiAdvisor
  closeDialog: 'Close dialog',
  presetOllama: 'Local Ollama',
  presetCustom: 'Custom',
  aiSettingsDesc:
    'Offline recognition works without AI. AI is only called when you test connection or click Ask AI, sending only names and redacted paths — never file contents.',
  presetsAria: 'API Presets',
  modelNameLabel: 'Model Name',
  keySavedPlaceholder: 'Saved (leave blank to keep existing key)',
  keyOllamaPlaceholder: 'Optional for local Ollama',
  modelPlaceholder: 'Exact model name on the endpoint',
  aiEndpointNotice: 'HTTPS or localhost HTTP only. Test connection sends no disk info.',
  clearConfig: 'Clear',
  testConn: 'Test Connection',
  saveConfig: 'Save',
  testPassed: 'Connection test passed. No disk data was sent.',
  configCleared: 'AI configuration cleared and disabled.',
  configSaved: 'Saved locally. Confirmation is still required before each lookup.',
  aiConfirmTitle: 'AI Purpose Lookup',
  aiTargetPrefix: 'Target: ',
  aiSendTo: 'Send to',
  aiMetadataNote1:
    'Sends only name, redacted path, size, file count, top 20 child names, and extension breakdown. ',
  aiMetadataNote2: 'File contents are never read or sent.',
  aiMetadataNote3: ' Names may still contain personal info.',
  aiDisclaimer: 'AI advice is for reference only and never bypasses system protection.',
  confirmSendAi: 'Send Metadata & Analyze',
}

const BACKEND_EN: Record<string, string> = {
  // cleaner.rs protection reasons
  '系统或应用数据受保护': 'Protected system or app data',
  '含有跳过或受保护的项目，无法完整核对': 'Contains skipped or protected items',
  '扫描根目录不可移入回收站': 'Scan root cannot be recycled',
  '根目录不可移入回收站': 'Drive root cannot be recycled',
  '仅可写的本地固定 NTFS 磁盘允许回收': 'Only writable fixed local NTFS drives support recycling',
  '内容或路径已变化，请重新扫描后再试。': 'Contents or path changed; please rescan.',
  '路径无法安全显示': 'Path cannot be safely displayed',
  '文件名存在不可见控制字符': 'Filename contains invisible control characters',

  // advisor.rs impacts
  '确认相关软件已退出后可清理；缓存通常会重建，首次打开可能更慢。':
    'Safe to clean after closing the app; caches rebuild automatically.',
  '可能是唯一副本或原始素材，确认已备份前不要删除。':
    'May be the only copy or original media; verify backups before deleting.',
  '直接删除会影响应用或游戏运行；如不再使用，优先从官方客户端卸载。':
    'Deleting breaks the app or game; uninstall via its official launcher if unused.',
  '有关的本地任务将无法使用这些模型，可能需重新下载或训练。':
    'Local AI tasks using these models will stop working and require re-downloading.',
  '先关闭项目，且确认依赖可重装；下次安装或构建会重新生成。':
    'Close the project first; dependencies or build artifacts will regenerate on next build.',
  '可能包含源码、配置和未提交改动，确认版本库及备份后再处理。':
    'May contain source code or uncommitted changes; verify git/backups first.',
  '由系统使用，删除可能导致系统或应用无法正常工作，请勿手动清理。':
    'Used by Windows; deleting may break the OS or apps. Do not remove.',
  '仅凭现有信息无法判断，先确认内容与是否已有备份。':
    'Cannot determine automatically; verify contents and backups first.',
  '该项目受保护或暂不能安全核验，Sift 不会执行回收。':
    'Protected or cannot be safely verified; Sift will not recycle this item.',
  '受保护或需进一步核验的项目': 'Protected or unverified item',

  // advisor.rs purposes
  '未知用途 · 请打开确认': 'Unknown · Open to verify',
  'Windows 虚拟内存页文件': 'Windows virtual memory pagefile',
  'Windows 系统休眠文件': 'Windows hibernation file',
  'Windows 系统交换文件': 'Windows swap file',
  '安全密钥、证书或服务凭据': 'Security keys, certificates, or credentials',
  '可能导致聊天记录或本地备份丢失。': 'May cause chat history or local backup loss.',
  '微信或 QQ 聊天数据与索引': 'WeChat / QQ chat database & index',
  '删除后可能无法登录服务器、解密文件或恢复账号配置。':
    'Deleting may break server logins, decryption, or account recovery.',
  'Windows 系统及组件目录': 'Windows OS & system components',
  '系统组件与运行库目录': 'Windows system components & runtimes',
  '已安装应用程序的主目录': 'Installed applications directory',
  '各用户共用的应用配置与数据': 'Shared application data & config',
  '本机所有用户的账户资料目录': 'Local user profiles directory',
  'Windows 用来暂存已回收项目': 'Windows Recycle Bin storage',
  '请通过 Windows 回收站管理，别直接改动这个目录。':
    'Manage via Windows Recycle Bin; do not modify directly.',
  '系统还原与卷管理数据目录': 'System Restore & volume metadata',
  'Windows 启动或系统恢复文件': 'Windows boot or recovery files',
  '个人软件设置和本地数据': 'Personal app settings & local data',
  '可能丢失应用设置、存档和聊天记录。': 'May lose app settings, saves, and chat history.',
  '个人资料与媒体的主要目录': 'Personal documents & media folder',
  '系统或应用写入的临时数据': 'System or app temporary files',
  '关闭有关应用，确认没有正在安装或处理的任务；必要时应用会重建。':
    'Close related apps first; recreated automatically if needed.',
  'NVIDIA 显卡着色器缓存': 'NVIDIA GPU shader cache',
  '显卡或游戏的着色器缓存': 'GPU or game shader cache',
  '浏览器网页、脚本或渲染缓存': 'Browser web, script, or GPU cache',
  '聊天软件缓存或安装包暂存目录': 'Chat app cache or staged installers',
  '确认不是聊天附件的唯一副本，再关闭应用清理。':
    'Ensure attachments are backed up, then close the app before cleaning.',
  '剪辑软件生成的预览或渲染缓存': 'Video editor preview or render cache',
  '关闭剪辑软件并确认素材、项目仍在；软件可能重新生成预览。':
    'Close the editor first; previews will regenerate if needed.',
  '程序崩溃转储和故障诊断记录': 'Application crash dumps & diagnostics',
  '删除不影响正常运行，但会失去这些故障诊断材料。':
    'Safe to delete; only diagnostic crash logs will be removed.',
  'JavaScript 项目安装的依赖包': 'JavaScript project dependencies',
  'Rust 项目的编译产物与构建缓存': 'Rust build artifacts & target cache',
  'Python 项目独立的包与运行环境': 'Python virtual environment',
  '若有依赖清单可重建；手动安装的包需要重新配置。':
    'Rebuildable from requirements/pyproject; manual packages need reinstall.',
  'Python 自动编译生成的字节码缓存': 'Python bytecode cache',
  'Gradle 构建和已下载依赖的缓存': 'Gradle build & dependency cache',
  'JavaScript 包管理器的下载缓存': 'JS package manager download cache',
  'Python pip 下载的安装包缓存': 'Python pip package cache',
  'Steam 游戏安装库与下载数据': 'Steam game library & downloads',
  '游戏客户端与游戏本体安装目录': 'Game launcher & installed games',
  '本地 AI 工具、模型或权重目录': 'Local AI tools, models, or weights',
  '浏览器或应用保存的下载文件': 'Browser & app downloads folder',
  '目标可能包含安装包或个人资料，请逐项检查。':
    'May contain installers or personal files; review items individually.',
  '视频剪辑项目草稿与工程数据': 'Video editor project drafts',
  '可能失去未导出的剪辑项目，不再编辑且有备份时才清理。':
    'May lose unexported projects; clean only if backed up.',
  '应用或安装过程生成的临时文件': 'App or installer temporary file',
  '运行日志或崩溃诊断记录文件': 'Runtime log or crash dump file',
  '确认当前服务不依赖这份记录；删除后无法用它追查故障。':
    'Ensure no active service needs this log; cannot trace past crashes after removal.',
  '应用留下的备份或旧版本文件': 'App backup or legacy version file',
  '只在确认已有另一份可用备份、且不需要回退时删除。':
    'Delete only if another backup exists and rollback is unneeded.',
  '可能是视频片段或 TypeScript 源码': 'Video transport stream or TypeScript source',
  '两种文件使用相同后缀，先确认实际用途再决定。':
    'Both share the .ts extension; verify before deleting.',
  '游戏或软件读取的资源包文件': 'Game or app resource archive',
  '游戏使用的客户端资源封包': 'Game client asset bundle',
  '本地模型权重或模型检查点文件': 'Local AI model weights or checkpoint',
  '视频、演示录制或屏幕录屏文件': 'Video or screen recording',
  '照片、设计稿或其他图像素材': 'Photo, design, or image asset',
  '文档、表格或项目资料文件': 'Document, spreadsheet, or notes',
  '打包保存的压缩归档文件': 'Compressed archive file',
  '确认解压后文件仍在，或压缩包不是唯一备份。':
    'Ensure extracted files exist or this archive is not the sole copy.',
  '安装程序、可执行程序或磁盘镜像': 'Installer, executable, or disk image',
  '检查它是否仍在用；删除虚拟磁盘可能丢失其中的数据。':
    'Check if still needed; deleting virtual disks loses data inside.',
  '音乐、录音或音频工作素材文件': 'Music, recording, or audio asset',
  '源码、依赖配置与版本记录的开发项目': 'Source code & development project',
  '本地 AI 模型与权重文件目录': 'Local AI models & weights folder',
  '视频、录屏和剪辑片段合集': 'Videos & screen recordings folder',
  '照片、设计图与图片素材目录': 'Photos & image assets folder',
  '办公文档与个人资料目录': 'Documents & personal files folder',
  '安装包、磁盘镜像或压缩包合集': 'Installers, disk images, or archives',
  '先检查是否仍需安装、还原或备份其中的数据。':
    'Check if installers or backups inside are still needed.',
  '音乐、录音和音频素材合集': 'Music & audio assets folder',
}

export function translateText(text: string, lang: Lang): string {
  if (lang === 'zh' || !text) return text
  const direct = BACKEND_EN[text]
  if (direct) return direct
  const suffix = '该位置受保护，Sift 不会执行回收。'
  if (text.endsWith(suffix)) {
    const prefix = text.slice(0, -suffix.length)
    const translatedPrefix = BACKEND_EN[prefix] ?? prefix
    return `${translatedPrefix} This location is protected; Sift will not recycle it.`
  }
  return text
}

export function translateAdvice(advice: Advice, lang: Lang): Advice {
  if (lang === 'zh') return advice
  return {
    ...advice,
    purpose: translateText(advice.purpose, lang),
    impact: translateText(advice.impact, lang),
  }
}

export type Strings = typeof zh

interface I18nContextValue {
  lang: Lang
  setLang: (lang: Lang) => void
  toggleLang: () => void
  t: Strings
}

const I18nContext = createContext<I18nContextValue>({
  lang: 'zh',
  setLang: () => {},
  toggleLang: () => {},
  t: zh,
})

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLang] = useState<Lang>(initialLang)

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, lang)
    } catch {
      // ignore storage errors
    }
    document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN'
    document.title = lang === 'en' ? 'Sift · Disk Space Analyzer' : 'Sift · 磁盘空间分析'
  }, [lang])

  const toggleLang = () => setLang((prev) => (prev === 'zh' ? 'en' : 'zh'))
  const t = lang === 'en' ? en : zh

  return (
    <I18nContext.Provider value={{ lang, setLang, toggleLang, t }}>
      {children}
    </I18nContext.Provider>
  )
}

export function useI18n() {
  return useContext(I18nContext)
}
