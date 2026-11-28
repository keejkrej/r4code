# r4code Visual & Interaction Parity Specification (T3 Code v0.1.14 -> Rust + Rune)

> **Source of truth:** Extracted directly from `C:\Users\ctyja\workspace\t3code` (`d5b30c6b3a`, `v0.1.14-nightly.20261128.5385`) and adapted to Rune UI idioms verified against `C:\Users\ctyja\workspace\rune` and `C:\Users\ctyja\workspace\opencode-rune`.
> **Scope:** Builder-ready specification for `src/ui/{theme,state,shell,sidebar,timeline,composer,right_panel,terminal,overlays}` and `src/bin/r4code.rs`.

---

## 1. Exact Theme Palettes (6 Dual-Mode Themes = 12 Palettes)

All OKLCH theme definitions in `t3code/packages/shared/src/themePalettes.ts` are pre-converted below to exact sRGB `#rrggbb` hex values for direct `rune::Color` construction.

### 1.1 Stock Theme (`stock` / `t3-code`) — Dark & Light

> **Desktop CSS parity note (`apps/web/src/index.css`):** On Stock Dark, the live desktop app sets `--background: #000000` (true black canvas matching the `#000000` sidebar) with `rgba(255,255,255,0.08)` borders, `rgba(255,255,255,0.11)` input borders, `#111111` raised card/composer surface, and `#141414` user message bubble. Both the exact CSS live values and the theme palette sheet values are listed below; **prefer the Live CSS values for Stock Dark canvas/borders** for 1:1 visual parity with `T3 Code (Nightly).exe`.

| Semantic Role | Stock Dark (Live CSS / Palette) | Stock Light |
|---|---|---|
| `canvas` / `background` | `#000000` (palette `#0a0a0a`) | `#fcfcfc` |
| `sidebar` | `#000000` | `#fafafa` |
| `toolbar` | `#000000` (palette `#0a0a0a`) | `#fcfcfc` |
| `toolbarBorder` | `rgba(255,255,255,0.08)` (`#191919`) | `#e4e4e7` |
| `toolbarControl` | `#111111` | `#ffffff` |
| `toolbarControlHover` | `#141414` (`rgba(255,255,255,0.04)`) | `#f4f4f5` |
| `surface` / `card` / `composer` | `#111111` | `#ffffff` |
| `surfaceRaised` | `#111111` | `#fcfcfc` |
| `surfaceOverlay` / `popover` | `#111111` | `#ffffff` |
| `messageSurface` (user bubble) | `#141414` | `#f4f4f5` |
| `messageForeground` | `#f5f5f5` | `#27272a` |
| `sidebarRowHover` | `rgba(255,255,255,0.08)` (`#131313`) | `#fcfcfc` |
| `sidebarRowSelected` | `rgba(255,255,255,0.07)` (`#111111`) | `#ffffff` |
| `sidebarRowActive` | `rgba(255,255,255,0.11)` (`#1a1b1b`) | `#ffffff` |
| `border` | `rgba(255,255,255,0.08)` (`#191919`) | `#e4e4e7` |
| `sidebarBorder` | `rgba(255,255,255,0.08)` (`#141414`) | `#e4e4e7` |
| `input` (control border) | `rgba(255,255,255,0.11)` (`#1e1e1e`) | `#d4d4d8` |
| `text` / `foreground` | `#f5f5f5` | `#27272a` |
| `textMuted` / `mutedForeground` | `#818181` (neutral-400 `#a3a3a3`) | `#71717b` |
| `sidebarForeground` | `#f1f3f7` | `#27272a` |
| `sidebarMutedForeground` | `#a3a3a3` | `#71717b` |
| `secondaryLabel` | `#8f8f8f` (palette `#818181`) | `#71717b` |
| `iconMuted` / `placeholder` | `#818181` | `#71717b` |
| `accent` / `primary` / `focus` | `#346bf1` | `#1b4ed8` |
| `accentForeground` / `primaryFg` | `#ffffff` | `#ffffff` |
| `messageAction` (Send CTA) | `#346bf1` | `#1b4ed8` |
| `messageActionHover` | `#3061d9` | `#3160db` |
| `accentSurface` (hover fill) | `#141414` (`rgba(255,255,255,0.04)`) | `#f4f4f5` |
| `accentSurfaceForeground` | `#f5f5f5` | `#18181b` |
| `secondary` / `muted` | `#111111` (`rgba(255,255,255,0.03)`) | `#fafafa` |
| `error` / `errorFg` / `errorSurface` | `#fb414a` / `#ff6467` / `#301214` | `#fb2c36` / `#c10007` / `#fcebec` |
| `warning` / `warningFg` / `warningSurface` | `#fe9a00` / `#ffb900` / `#312108` | `#fe9a00` / `#bb4d00` / `#fcf4e8` |
| `success` / `successFg` | `#10b981` / `#34d399` | `#10b981` / `#047857` |
| `info` / `infoFg` | `#3b82f6` / `#60a5fa` | `#3b82f6` / `#1d4ed8` |
| `guest` / `guestFg` / `guestSurface` | `#d946ef` / `#f0abfc` / `rgba(217,70,239,0.14)` | `#d946ef` / `#c026d3` / `rgba(217,70,239,0.14)` |
| `update` / `updateFg` / `updateSurface` | `#346bf1` / `#51a2ff` / `#121b34` | `#1b4ed8` / `#1b4ed8` / `#e0e6f7` |
| `codeBackground` / `codeForeground` | `#111111` / `#f5f5f5` | `#ffffff` / `#27272a` |
| `terminalBackground` / `terminalFg` | `#0a0a0a` / `#f5f5f5` | `#fcfcfc` / `#27272a` |
| `terminalCursor` / `terminalSelection` | `#b4cbff` / `rgba(180,203,255,0.25)` (`#343a47`) | `#26384e` / `rgba(37,63,99,0.20)` (`#d0d6dd`) |
| `scrollbarThumb` / `scrollbarHover` | `rgba(255,255,255,0.36)` / `rgba(255,255,255,0.45)` | `#d9d9d9` / `#bfbfbf` |
| `searchMatch` / `searchMatchFg` | `#8c6c1f` / `#f5f5f5` | `#ffde8b` / `#21180a` |
| `searchMatchActive` / `ActiveFg` | `#eea52b` / `#21180a` | `#eea52b` / `#21180a` |
| `dialogScrim` | `rgba(0,0,0,0.64)` | `rgba(252,252,252,0.60)` |

### 1.2 Built-In Named Themes (Dark Variants)

| Role | `t3-chat` Dark | `grove` Dark | `ocean` Dark | `ember` Dark | `iris` Dark |
|---|---|---|---|---|---|
| `canvas` / `toolbar` | `#1f1a24` | `#1b2821` | `#17212b` | `#291e1a` | `#1d1929` |
| `sidebar` | `#171018` | `#21362b` | `#1e2d3b` | `#39281f` | `#272139` |
| `surface` | `#29232d` | `#1b2821` | `#17212b` | `#291e1a` | `#1d1929` |
| `surfaceRaised` | `#2c2631` | `#36413c` | `#333b45` | `#433835` | `#383443` |
| `surfaceOverlay` | `#100a0e` | `#444d49` | `#414851` | `#4f4543` | `#454250` |
| `messageSurface` | `#2b2431` | `#37664d` | `#375871` | `#704b34` | `#4b3d72` |
| `messageForeground` | `#f2ebfa` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `sidebarRowHover` | `#261922` | `#2a4938` | `#283e50` | `#4f3528` | `#352c4f` |
| `sidebarRowSelected` | `#261922` | `#325c46` | `#324f66` | `#654330` | `#433766` |
| `sidebarRowActive` | `#261922` | `#2f5641` | `#2f495f` | `#5d3f2d` | `#3f345e` |
| `border` | `#27242c` | `#415f4f` | `#405567` | `#664c3f` | `#4d4366` |
| `sidebarBorder` | `#322028` | `#6f7a75` | `#6d757f` | `#7e716e` | `#736d7e` |
| `input` | `#302029` | `#4f725f` | `#4f677b` | `#7a5d4d` | `#5d527b` |
| `text` | `#f9f8fb` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `textMuted` | `#e7d0dd` | `#919595` | `#8d8f97` | `#968e8f` | `#8e8a95` |
| `sidebarForeground` | `#f4f4f5` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `sidebarMutedFg` | `#e7d0dd` | `#9da3a2` | `#989ca5` | `#a49998` | `#9792a0` |
| `placeholder` | `#968d9f` | `#a9abab` | `#a4a4ac` | `#aba3a5` | `#a29ea8` |
| `accent` / `focus` | `#a3004c` / `#db2777` | `#69d69a` | `#70b9ee` | `#f09a64` | `#9d7df2` |
| `accentForeground` | `#fbd0e8` | `#241523` | `#241523` | `#241523` | `#241523` |
| `messageAction` | `#a3004c` | `#e3b34e` | `#5bd0d6` | `#f78a7a` | `#f099d8` |
| `messageActionHover` | `#a2004c` | `#e6bc63` | `#6fd6db` | `#f8988a` | `#f2a5dd` |
| `messageActionFg` | `#fbd0e8` | `#241523` | `#241523` | `#241523` | `#241523` |
| `accentSurface` | `#463753` | `#325c46` | `#324e66` | `#644330` | `#433765` |
| `secondary` / `muted` | `#362d3d` / `#423a45` | `#2a4b39` / `#253e31` | `#293f52` / `#233544` | `#513728` / `#432e23` | `#362d51` / `#2d2643` |
| `error` / `errorFg` / `Surf` | `#9d174d` / `#fbd0e8` / `#331a2b` | `#fb414a` / `#ff6668` / `#3f2c28` | `#fb414a` / `#ff6467` / `#3c2630` | `#fb414a` / `#ff6467` / `#4a2321` | `#fb414a` / `#ff6467` / `#40202e` |
| `warning` / `warnFg` / `Surf` | `#f59e0b` / `#fbbf24` / `#412f20` | `#fe9a00` / `#ffb900` / `#3f3a1c` | `#fe9a00` / `#ffb900` / `#3c3424` | `#fe9a00` / `#ffb900` / `#4b3215` | `#fe9a00` / `#ffb900` / `#412e23` |
| `codeBackground` | `#1f1a24` | `#28342e` | `#252e38` | `#362b27` | `#2a2736` |
| `codeForeground` | `#d8c3ef` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `terminalBg` / `Fg` | `#1f1a24` / `#f9f8fb` | `#1b2821` / `#fffaff` | `#17212b` / `#fffaff` | `#291e1a` / `#fffaff` | `#1d1929` / `#fffaff` |
| `terminalCursor` | `#db2777` | `#69d69a` | `#70b9ee` | `#f09a64` | `#9d7df2` |
| `terminalSelection` | `#362d3d` | `#36654c` | `#36566f` | `#6e4934` | `#4a3c70` |

### 1.3 Built-In Named Themes (Light Variants)

| Role | `t3-chat` Light | `grove` Light | `ocean` Light | `ember` Light | `iris` Light |
|---|---|---|---|---|---|
| `canvas` / `toolbar` | `#fdf7fd` | `#f3f7f4` | `#f5f7f8` | `#f9f7f5` | `#f8f7f9` |
| `sidebar` | `#f2e1f4` | `#e2ede7` | `#e4ecf2` | `#f3eae5` | `#edeaf4` |
| `surface` | `#faf3fb` | `#f3f7f4` | `#f5f7f8` | `#f9f7f5` | `#f8f7f9` |
| `surfaceRaised` | `#fdfafd` | `#ecefed` | `#edeff1` | `#f1efee` | `#f0eff2` |
| `surfaceOverlay` | `#ffffff` | `#e7e9e8` | `#e8e9eb` | `#ece9e9` | `#ebe9ed` |
| `messageSurface` | `#f7def2` | `#cce1d7` | `#d0dfeb` | `#ebdad1` | `#e0d9ee` |
| `messageForeground` | `#492c61` | `#241523` | `#241523` | `#241523` | `#241523` |
| `sidebarRowHover` | `#f8f8f7` | `#cae0d5` | `#cdddea` | `#ead8cf` | `#ded8ed` |
| `sidebarRowSelected` | `#f8f8f7` | `#b2d2c3` | `#b7cfe2` | `#e2c6b8` | `#cfc6e6` |
| `sidebarRowActive` | `#f8f8f7` | `#bad7c9` | `#bed4e5` | `#e5ccc0` | `#d4cce8` |
| `border` | `#eee1ed` | `#cbd5d1` | `#cdd4dc` | `#ddd2ce` | `#d6d1de` |
| `sidebarBorder` | `#eceae9` | `#cbd3d0` | `#cdd2d9` | `#dad0ce` | `#d5d0db` |
| `input` | `#e7c1dc` | `#becbc5` | `#c0c9d4` | `#d4c6c1` | `#ccc5d6` |
| `text` | `#501854` | `#241523` | `#241523` | `#241523` | `#241523` |
| `textMuted` | `#ac1668` | `#746c73` | `#746c75` | `#766c74` | `#766c76` |
| `sidebarForeground` | `#454554` | `#241523` | `#241523` | `#241523` | `#241523` |
| `sidebarMutedFg` | `#ac1668` | `#6b666c` | `#6c6570` | `#71646b` | `#6f6471` |
| `placeholder` | `#8b5f90` | `#716971` | `#716972` | `#736971` | `#736973` |
| `accent` / `focus` | `#db2777` | `#1b7d50` | `#2672af` | `#ae552a` | `#7253b9` |
| `accentForeground` | `#ffffff` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `messageAction` | `#db2777` | `#8f6410` | `#0a6f75` | `#b23535` | `#a82c87` |
| `messageActionHover` | `#c12269` | `#7e580e` | `#096267` | `#9d2f2f` | `#942777` |
| `messageActionFg` | `#ffffff` | `#fffaff` | `#fffaff` | `#fffaff` | `#fffaff` |
| `accentSurface` | `#f3e6f5` | `#d5e6dd` | `#d8e4ee` | `#eee0d9` | `#e5e0f0` |
| `secondary` / `muted` | `#f1c4e6` / `#eaa7cb` | `#e2ede7` / `#e6f0ea` | `#e4ecf2` / `#e8eff4` | `#f3eae5` / `#f4ede9` | `#edeaf4` / `#f0edf6` |
| `error` / `errorFg` / `Surf` | `#f7086c` / `#9d174d` / `#fde4f1` | `#fb2c36` / `#c10007` / `#f4e7e5` | `#fb2c36` / `#c10007` / `#f5e6e9` | `#fb2c36` / `#c10007` / `#f9e7e6` | `#fb2c36` / `#c10007` / `#f8e6ea` |
| `warning` / `warnFg` / `Surf` | `#f59e0b` / `#b05109` / `#fcf0ea` | `#fe9a00` / `#b64a00` / `#f4f0e1` | `#fe9a00` / `#b74b00` / `#f6efe4` | `#fe9a00` / `#b84b00` / `#f9efe2` | `#fe9a00` / `#b84b00` / `#f8efe5` |
| `codeBackground` | `#f5ecf9` | `#eef1ef` | `#f0f1f3` | `#f3f1f0` | `#f2f1f4` |
| `codeForeground` | `#673c8b` | `#241523` | `#241523` | `#241523` | `#241523` |
| `terminalBg` / `Fg` | `#fdf7fd` / `#501854` | `#f3f7f4` / `#241523` | `#f5f7f8` / `#241523` | `#f9f7f5` / `#241523` | `#f8f7f9` / `#241523` |
| `terminalCursor` | `#db2777` | `#1b7d50` | `#2672af` | `#ae552a` | `#7253b9` |
| `terminalSelection` | `#f1c4e6` | `#cce1d7` | `#d0dfeb` | `#ebdad1` | `#e0d9ee` |

### 1.4 Diff Semantic Colors (Theme-Independent)

| Scheme | Role | Dark | Light |
|---|---|---|---|
| `red-green` (default) | Addition accent / fg | `#10b981` / `#34d399` | `#10b981` / `#047857` |
| `red-green` | Addition line bg / word bg | `rgba(16,185,129,0.14)` / `rgba(16,185,129,0.28)` | `rgba(16,185,129,0.12)` / `rgba(16,185,129,0.26)` |
| `red-green` | Deletion accent / fg | `#fb414a` / `#f87171` | `#ef4444` / `#b91c1c` |
| `red-green` | Deletion line bg / word bg | `rgba(239,68,68,0.15)` / `rgba(239,68,68,0.30)` | `rgba(239,68,68,0.12)` / `rgba(239,68,68,0.24)` |
| `red-green` | Modified file icon | `rgba(96,165,250,0.65)` | `#4764a6` (`50% info + muted`) |
| `blue-orange` (colorblind) | Addition accent / fg | `#60a5fa` / `#60a5fa` | `#2563eb` / `#2563eb` |
| `blue-orange` | Deletion accent / fg | `#fb923c` / `#fb923c` | `#ea580c` / `#ea580c` |
| `blue-orange` | Modified file icon | `rgba(163,163,163,0.65)` | `#71717b` |

### 1.5 Thread Status Pill Colors (8 States + Priority Order)

Evaluated in strict priority order (from `Sidebar.logic.ts::resolveThreadStatusPill`):

| Priority | Status Label | Dot Color (Dark / Light) | Text Color (Dark / Light) | Pulse |
|---|---|---|---|---|
| 1 | `Pending Approval` | `rgba(252,211,77,0.90)` / `#f59e0b` | `rgba(252,211,77,0.90)` / `#d97706` | No |
| 2 | `Awaiting Input` | `rgba(165,180,252,0.90)` / `#6366f1` | `rgba(165,180,252,0.90)` / `#4f46e5` | No |
| 3 | `Guest Request` | `#d946ef` / `#d946ef` | `#f0abfc` / `#c026d3` | No |
| 4 | `Connecting` / `Reconnecting` / `Offline` | `#a3a3a3` / `#71717b` | `#a3a3a3` / `#71717b` | No |
| 5 | `Working` / `Connecting` (active run) | `rgba(125,211,252,0.80)` / `#0ea5e9` | `rgba(125,211,252,0.80)` / `#0284c7` | **Yes** (2s stepped) |
| 6 | `Waiting` (subagent / background) | `#a3a3a3` / `#71717b` | `#a3a3a3` / `#71717b` | No |
| 7 | `Failed` (unseen run failure) | `rgba(252,165,165,0.90)` / `#ef4444` | `rgba(252,165,165,0.90)` / `#dc2626` | No |
| 8 | `Plan Ready` | `rgba(196,181,253,0.90)` / `#8b5cf6` | `rgba(196,181,253,0.90)` / `#7c3aed` | No |
| 9 | `Completed` (unseen completion) | `rgba(110,231,183,0.90)` / `#10b981` | `rgba(110,231,183,0.90)` / `#059669` | No |
| — | Running Terminal indicator (inline icon) | — | `rgba(94,234,212,0.90)` / `#0d9488` | **Yes** |

### 1.6 Terminal ANSI 16-Color Palettes (`ThreadTerminalDrawer.tsx`)

- **Dark (0..15):** `#000000`, `#cd3131`, `#0dbc79`, `#e5e510`, `#2472c8`, `#bc3fbc`, `#11a8cd`, `#e5e5e5`, `#666666`, `#f14c4c`, `#23d18b`, `#f5f543`, `#3b8eea`, `#d670d6`, `#29b8db`, `#e5e5e5`
- **Light (0..15):** `#000000`, `#cd3131`, `#107c10`, `#949800`, `#0451a5`, `#bc05bc`, `#0598bc`, `#555555`, `#666666`, `#cd3131`, `#14ce14`, `#b5ba00`, `#0451a5`, `#bc05bc`, `#0598bc`, `#a5a5a5`

---

## 2. Exact Layout Geometry, Typography & Rune Idioms

### 2.1 Region Dimensions & Breakpoints

| Element | Default | Min | Max | Notes |
|---|---|---|---|---|
| Window initial size | `1440 x 900` | `840 x 600` | — | Visual verification snapshots run at `1440x900 @ 2x` |
| Topbar / Titlebar height | `52 px` (`40 px` WCO) | `40 px` | `52 px` | `cx.titlebar_height(52.0)` on Windows |
| Left Sidebar width | `256 px` (`16 rem`) | `208 px` (`13 rem`) | `vw - 640 px` | Double-click rail resets to `256 px`; collapses offcanvas (`Mod+B`) |
| Main Content min width | — | `640 px` (`40 rem`) | — | Sibling column min when right panel open: `360 px` |
| Chat Lane max-width | `736 px` (`46 rem` comfortable) | — | `1152 px` (`72 rem` wide) / `100%` (`full`) | Horizontal padding: `48 px` (`3 rem`) when `>= 640 px`, else `12 px` |
| Thread Details Panel width | `280 px` (`17.5 rem`) | `280 px` | `280 px` | Inline on right of chat lane; switches to popover below `980 px` |
| Right Panel width | `540 px` | `360 px` | `min(70% vw, row_w - 360)` | Maximized mode (`Mod+Alt+E`) fills workspace column |
| Bottom Terminal Drawer height | `260 px` | `180 px` | `min(75% vh, col_h - header - composer)` | Resizable via top drag bar |
| Settings Nav Sidebar width | `240 px` (`w-60`) | `56 px` (`< 768 px` icon rail) | `240 px` | Inside `AppRouteModal` (max width `1024 px` / `90% vw`, `86% vh`) |
| Command Palette width | `620 px` (`max-w-xl`) | `360 px` | `640 px` | List max-height `min(448 px, 70% vh)` (`tall-list`: `544 px`) |
| Scrollbar width | `6 px` | — | — | Thumb radius `3 px`, transparent track |

### 2.2 Spacing & Border Radii

- **Radii (`--radius: 8px`):** `sm = 4px` (inline code, badges, kbd), `md = 6px` (sidebar rows, menu items, buttons `xs`/`sm`), `lg = 8px` (default controls, code blocks, cards), `xl = 12px` (composer card, dialogs, thread details card), `2xl = 16px` (user message bubbles, queued bubbles, composer floating pill), `full = 9999px` (Send/Stop CTA pill, status dots, switches).
- **Control Heights:** Topbar icon button `28x28 px` (`1.75 rem`), sidebar search row `32 px`, sidebar thread row `36–52 px` (2-line compact), composer control chip `28 px` (`sm`) / `24 px` (`xs`), footer utility button `28x28 px`.
- **Insets:** Sidebar content padding `8 px`, sidebar row horizontal padding `10 px`, floating popover padding `12 px`, command palette shell padding `8 px`, command footer padding `8 px 16 px`.
- **Elevations (Shadows):**
  - Composer light: `0 1px 2px rgba(0,0,0,0.05)`; dark: `0 14px 32px -18px rgba(0,0,0,0.75)`
  - Dialog light: `0 24px 64px -24px rgba(0,0,0,0.65)`; dark: `inset 0 1px rgba(255,255,255,0.04), 0 24px 72px -20px rgba(0,0,0,0.90)`
  - Glass surface opacity default `80%` (setting range `40%–100%`), blur `12 px` light / `16 px` dark.

### 2.3 Typography Scale

- **Sans Stack:** `-apple-system, BlinkMacSystemFont, "Inter Variable", "Segoe UI", system-ui, sans-serif` (embed Inter Variable or rely on Rune embedded Inter + DirectWrite Segoe UI fallback on Windows).
- **Mono Stack:** `"SF Mono", "SFMono-Regular", Menlo, Consolas, "Liberation Mono", monospace` (JetBrains Mono / Consolas fallback).
- **Configurable Base Sizes (`settings.ts`):**
  - Interface base: **`16 px`** (range `12–20`)
  - Composer prompt: **`14 px`** (range `12–20`)
  - Code / Diffs: **`13 px`** (range `10–18`)
  - Terminal: **`12 px`** (range `8–20`)
- **Type Ramp:**
  - `5xs`: `7 px` / `7 px` (provider sub-badge)
  - `4xs`: `8 px` / `8 px` (micro badge)
  - `3xs`: `10 px` / `14 px` (jump hints, stack counts, kbd)
  - `2xs`: `11 px` / `16 px` (sidebar metadata, timestamps, status pills, section labels)
  - `xs`: `12 px` / `16 px` (tool rows, diff headers, composer strips, breadcrumbs)
  - `sm`: `14 px` / `20 px` (sidebar titles, buttons, composer input, user messages, markdown tables)
  - `base`: `15 px` / `24 px` (assistant markdown prose)
  - Markdown headings (weight `600`, `lh 1.3`): `h1 = 20 px`, `h2 = 18 px`, `h3 = 16 px`, `h4..h6 = 14 px` (`h6` uses `textMuted`).
  - Numeric labels (counts, durations, line numbers, costs, usage): enable OpenType tabular figures (`font.features("\"tnum\"")`).

### 2.4 Rune Implementation Idioms (from `opencode-rune`)

1. **Flex scroll rule:** Every intermediate `col()` between the window root and a `.scroll(...)` viewport MUST set `.grow(1.0).min_h(0.0)` so Taffy bounds the scroll viewport instead of expanding offscreen.
2. **Borders:** `.border(1.0, color)` paints inside without taking layout space; add `.border_layout()` where CSS border adds to box geometry (badges, inputs, cards). Use `Shadow { spread: 0.5, color, .. }` for crisp 0.5px hairlines.
3. **Icons:** Define Lucide icons as `pub static ICON: rune::Icon = Icon { name, view: 24.0, body }` with **`stroke-width="1.75"`** (matching t3code's base CSS override of Lucide's 2.0px stroke), rendered via `rune::icon(&ICON, px).color(ink)`.
4. **Chat scroll:** Use `.scroll(ScrollSpec::stick_bottom()).scroll_bar(&kit)` on the timeline scroller so streaming chunks auto-follow when pinned at bottom and pause when the user scrolls up.
5. **Theme wiring:** Build `rune_kit::Kit::from_palette(...)` per theme + appearance; call `cx.titlebar_height(52.0)`, `cx.caption_color(...)`, `cx.foreground(pal.text)`, `cx.focus_ring(2.0, -2.0, pal.focus)`, and `cx.web_focus()` at the root view.
6. **Non-blocking UI thread:** Never run git, filesystem, PTY, or CLI provider I/O inside `view()` or UI event handlers — dispatch to worker threads and push state diffs back via `AppHandle::update(|s, tx| ...)`.

---

## 3. Component-by-Component Parity Specification

### 3.1 `shell` (`src/ui/shell/`) — Window Chrome, Layout & Empty States

- **Titlebar (`52 px`):** Draggable strip (`Titlebar::new(52.0)`). Left side (when sidebar collapsed): Sidebar toggle (`panel-left`, `Mod+B`), Back (`arrow-left`, `Mod+[`), Forward (`arrow-right`, `Mod+]`). Center/Left of main column: `ChatHeader` breadcrumb (`[ProjectFavicon + Name] / [Parent Thread] / [Thread Title v]` with inline double-click rename + click-to-open thread action menu + guest/linked badge). Right side (clear of Windows caption buttons): Thread Details toggle (`square-menu`, `Mod+Shift+B`), Terminal Drawer toggle (`panel-bottom`, `Mod+J`), Right Panel toggle (`panel-right`, `Mod+Alt+B`), Right Panel Maximize toggle (`maximize-2`/`minimize-2`, `Mod+Alt+E`, visible when right panel open).
- **3-Column + Bottom Layout:** `[Left Sidebar (resizable 208..vw-640)] | [Main Column: Header + (Chat Lane + Inline Thread Details 280px) + Bottom Terminal Drawer (resizable 180..75%vh)] | [Right Panel (resizable 360..70%vw)]`.
- **Empty / Onboarding States:**
  - **`NoProjectsHero`**: Centered hero ("What should we work on?", subtitle "Add a project, or start without one."), Primary button `+ Add project` (`plus`) -> opens Add Project palette flow; Outline button `Start without a project` (`message-square-dashed`) -> starts scratch thread.
  - **`NoActiveThreadState`**: Header "No active thread", centered "Pick a thread to continue" / "Select an existing thread or create a new one to get started."
  - **`WelcomePage`**: First-run checklist (provider CLI detection status for Codex/Claude/Pi/Agy/Fx + project folder scan/import + "Get started").
  - **Toast Region**: Bottom-right stacked toasts (`info`, `success`, `warning`, `error`, plus action button e.g. `Undo`).

### 3.2 `sidebar` (`src/ui/sidebar/`) — Projects, Triage Inbox & Search

- **Top Brand Row (`52 px`):** Sidebar toggle (`panel-left`), `T3` custom SVG wordmark + muted `Code` label, History Back/Forward buttons (`arrow-left`, `arrow-right`).
- **Search & Actions Bar (`32 px`):**
  - Search input (`search` icon, placeholder `"Search"`, clear `x` button): filters threads live by title, branch, project, and FTS message content; renders matching snippets with highlighted spans.
  - Project Scope Filter combobox (`folder` icon): `"All projects"` + list of projects (with monogram/favicon, pin toggle `pin`, environment badge) + `"+ Add project"` (`folder-plus`).
  - New Thread button (`square-pen`, tooltip `"New thread (Ctrl+N)"`, Shift+click creates in current project).
- **Thread Sections (Inbox Mode, default):**
  1. **Drafts** (unsent local drafts with `square-pen` badge, right-click `Discard draft`).
  2. **Pinned** (collapsible header `"Pinned"`, `pin` icon, drag-reorderable).
  3. **Active / Inbox** (threads needing attention or recently active; unread bold title vs read 75% muted).
  4. **Working** (optional collapsible shelf for actively running threads with live ticking elapsed duration `tabular-nums`).
  5. **Snoozed** (collapsible header `"Snoozed"`, `alarm-clock` icon, shows wake time or `"Indefinite"`).
  6. **Settled** (collapsible header `"Settled"`, `circle-check` icon, paginated first `10` then `+25` `"Show more"`).
- **Project-Folder Mode ("Boring" toggle in settings):** Groups active threads under collapsible project folder headers (`chevron-right`/`chevron-down`, project monogram/favicon, thread count, inline `+` new thread in project, shows `6` threads + `"Show more"` / `"Show less"`).
- **Thread Row Anatomy:**
  - Line 1: Provider/project icon (`14x14 px`, custom SVG per provider) + truncated Title (`14 px`, inline `<input>` on rename) + Right slot: relative time (`now`, `2m`, `3h`, `4d`) OR `Mod+1..9` Kbd jump hint while `Mod` is held.
  - Line 2: Status pill (colored `6px` dot + label from §1.5, or elapsed working duration) + Environment/branch chip (when multi-env or worktree) + PR badge (`git-pull-request` `#123` or stack count) + Running terminal icon (`terminal`, teal pulsing).
- **Thread Context Menu (exact items):** `Find in thread` (`text-search`), `New thread on <branch>` (`message-square-plus`), `Pin / Unpin thread` (`pin`/`pin-off`), `Settle / Un-settle thread` (`circle-check`), `Snooze >` (`clock`: 1h, 3h, Today 18:00, Tomorrow 09:00, Monday 09:00, Indefinitely, Custom...), `Rename thread` (`pencil`), `Regenerate title` (`refresh-cw`), `Mark unread` (`mail-open`), `Filter by <project>` (`folder-tree`), `Turn into project` (`folder-plus`), `Copy >` (`Path`, `Branch`, `Thread`, `Thread ID`), `Project settings` (`settings`), `Archive thread` (`archive`, disabled while running), `Delete` (`trash`, destructive red).
- **Footer (`SidebarChromeFooter`):** Host pressure warning banner (high CPU/RAM/low disk), Undo notice bar (`"Thread settled · Undo (Ctrl+Z)"`), Utility icon row: Settings (`settings`), Pull Requests (`git-pull-request`), Issues (`circle-dot`), Usage (`chart-no-axes-column`).

### 3.3 `timeline` (`src/ui/timeline/`) — Conversation Stream & Interactive Cards

- **Virtualized Scroll Lane:** Centered `max-w: var(--chat-content-max-width)` (`736px` / `1152px` / `100%`), `ScrollSpec::stick_bottom()`, sticky top fade, floating `Scroll to bottom` button (`arrow-down`) when scrolled up, optional right-edge `TimelineMinimap` ticks.
- **In-Thread Find Bar (`Mod+F`):** Floating top-right bar with search input, match counter (`3 / 12`), Previous (`chevron-up`), Next (`chevron-down`), Close (`x`); highlights matches (`searchMatch` / `searchMatchActive`).
- **Row Types:**
  1. **User Message Row**: Right-aligned bubble (`max-w: 80%`, `bg: messageSurface`, `radius: 16px`, `padding: 8px 12px`, `14px` text). Shows inline context chips (files, PRs, terminal selections), image thumbnail strip (click opens `ExpandedImageDialog`), hover action bar: `Copy` (`copy`), `Revert to checkpoint` (`rotate-ccw`, opens confirmation dialog), `Fork from here` (`git-fork`), timestamp. Agent/automation-sent user turns render with a collapsible fold header (`calendar-clock` / `messages-square`).
  2. **Assistant Message Row**: Full-width prose rendered via `rune_kit::Markdown` (`15px/24px`, headings, lists, task checkboxes, GFM tables with Copy-as-aligned-text/CSV, blockquotes, inline code pills, syntax-highlighted fenced code blocks with header bar: language label, Wrap toggle `text-wrap`, Copy `copy`, Preview toggle for HTML/Markdown/Mermaid). Hover footer: `Copy` (`copy`), model/provider label, elapsed duration, token count, timestamp.
  3. **Work Log / Reasoning & Tool Call Group**: Collapsible timeline block controlled by `ToolCallVisibility` (`showAll`, `hideSuccessful`, `hideAll`, `zen`):
     - **Thinking / Reasoning row**: Animated shimmer text `"Thinking…"` / `"Thought for 4s"`, expandable to monospace/muted reasoning transcript.
     - **Tool Call rows**: Icon by tool kind (`terminal` shell command, `file-pen` edit, `file-plus` write, `eye` read, `search` grep/glob, `globe` web, `bot` subagent, `wrench` MCP/dynamic) + 1-line summary + status icon (`loader-2` spinning / `check` green / `circle-alert` `#fca5a5` red) + duration. Expandable body shows command + live stdout/stderr (`CommandOutputPanel`) or clickable `"View diff"` chip that opens the Right Panel Diff tab on that tool call.
  4. **Pending Approval Row (Inline in Timeline)**: `WorkLogRow` with tool icon + command/file/permission detail + amber `shield` `"Waiting for approval"` + inline action buttons from `approval.options` (e.g., `Approve once`, `Approve for session`, `Decline`, or provider-native choices). Shows warning if provider process exited (`"Provider process is gone. Interrupt or restart the run to respond."`).
  5. **Proposed Plan Card**: Bordered card (`radius: 12px`, `bg: surface`), badge `"Proposed plan"`, extracted heading title, rendered markdown (auto-collapses at `> 900 chars` or `> 20 lines` with `"Expand plan"` toggle), overflow menu (`ellipsis`): `Copy plan`, `Download .md`, `Save to workspace…` (dialog with relative path input), and primary CTA `Implement plan` (switches interaction mode to default and dispatches).
  6. **Subagent / Delegation Nodes & Read-Only Bar**: Clickable subagent card in parent timeline (`bot` icon, task title, model, status pill, elapsed time) opening subagent in Right Panel tab or main view. Inside a subagent thread, composer is replaced by `ProviderSubagentBar` (provider icon, model + effort, live status/elapsed, `"Runs on its own"`, `Open parent` `arrow-up-left`).
  7. **Lifecycle / Handoff / Compaction / Worktree Setup Dividers**: Centered hairline divider with icon + label (`"Switched to Claude Sonnet 4.6"`, `"Conversation compacted"`, `"Forked from <parent>"`, or `WorktreeSetupCard` showing branch/setup-script progress + Cancel / Work locally / Open terminal).
  8. **Queued Messages Section**: Right-aligned dashed-border bubbles (`border-dashed`, `radius: 16px`, max 3 visible + `"Show all N queued"` toggle) with actions: `Send now` / Steer (`arrow-up`, `Mod+Shift+Enter`), `Edit` (`pencil`, `Alt+Up`), `Remove` (`x`).

### 3.4 `composer` (`src/ui/composer/`) — Prompt Input, Pickers & Context Strip

- **Attached Top Banner Stack** (flush above composer card):
  - **`ComposerPendingUserInputPanel`**: Multi-question card (`1 of N`), markdown question text, selectable option rows (radio or checkbox with `1..9` keyboard shortcuts + auto-advance on single-select), custom free-text fallback in composer, `Back` (`chevron-left`) + `Next question` / `Submit answers` primary CTA.
  - **System Banners**: `ThreadErrorBanner` (red surface + Retry/Dismiss), `ProviderStatusBanner` (missing binary / auth required -> `"Open provider settings"`), `UsageLimitRecoveryBanner` (amber warning + switch model suggestion), `BranchMismatchBanner`, `FreshSessionBanner` (`/clear` armed), `QueuedEditBanner` (`"Editing queued message · Cancel"`).
- **Attachment Strip**: Horizontal wrap of image thumbnails (`48x48 px`, click to expand, hover `x` to remove), file/folder chips (`file-text`/`folder` + name + `x`), and terminal-selection chips (`terminal` + `"Terminal L12–L28"` + `x`).
- **Composer Card (`radius: 12px`, `bg: surface`, `border: input`, focus ring `focus`):**
  - Multiline auto-growing `TextArea` (`14px` prompt font, min 1 line, max `220 px` with internal scroll), placeholder `"Ask anything, @ to mention, / for commands"` (or `"Reply to follow up…"` while running).
  - **Popup Command Menu** (`PopupList` anchored above caret):
    - `@` -> Workspace files & folders (fuzzy search), Pull Requests, Threads, Environments, Models (`@model`).
    - `/` -> Built-in commands (`/model`, `/side`, `/btw`, `/clear`) + active provider slash commands.
    - `$` -> Installed provider skills with source badge.
  - **Footer Left Controls**:
    - Attach button (`paperclip`, menu: `Attach files…`, `Attach folder…`).
    - **Model Picker Trigger (`Mod+Shift+M`)**: Provider icon + short model name + effort suffix (label or rising bars) + chevron. Opens multi-column popover: Left rail = provider instances + `"Favorites"` filter (`star`); Center = searchable model list with capability badges & `Mod+1..9` hints; Right column = **Reasoning Effort** selector (`Mod+Shift+E`, e.g. `Low` / `Medium` / `High` / `Max` / `XHigh`) + **Speed / Fast** toggle; Bottom footer = **Permissions 4-way segmented radio** (`Mod+Shift+A`).
    - **Permissions Chip** (shown outside model picker when mode differs from default): 4 modes with exact icons & copy:
      - `approval-required`: `lock` — `"Supervised"` — `"Ask before commands and file changes."`
      - `auto-accept-edits`: `pen-line` — `"Auto-accept edits"` — `"Auto-approve edits, ask before other actions."`
      - `auto`: `shield-check` — `"Auto"` — `"Supported providers approve routine actions; others still ask."`
      - `full-access`: `shield-off` — `"Full access"` — `"Allow commands and edits without prompts."`
    - **Interaction Mode Toggle**: `Default` vs `Plan` (`clipboard-list` / `map` badge when in Plan mode).
    - **Stash Badge** (`archive`, `Mod+S`): saves/restores draft prompts per thread.
  - **Footer Right Primary Actions**:
    - Dictation button (`mic`, `Mod+Shift+D`, disabled/tooltip if speech unconfigured).
    - Compact-before-send toggle (`minimize-2`, shown when context window nears limit).
    - **Primary Action Pill (`rounded-full`, `bg: messageAction`, `fg: messageActionForeground`)**:
      - Idle with content: `Send` (`arrow-up` icon).
      - Running with empty input: `Stop` (`square` stop icon, `bg: error` / neutral stop pill, 500ms post-stop click guard).
      - Running with content: `Queue` (`list-plus`) or `Steer` (`corner-up-right`, alternate via `Mod+Enter`), plus adjacent `Stop` icon button.
      - Editing queued message: `Save` (`check`).
      - Pending question: `Next question` / `Submit answer(s)`.
      - Resumable interrupted run: `Resume` (`play`).
- **Context Strip Below Composer (`BranchToolbar` for drafts/threads)**:
  - Host / Environment picker (`laptop`/`server` icon, `Mod+Shift+H`), Workspace Mode selector (`folder` Local / `folder-git-2` New worktree / `history` Previous worktree, `Mod+Shift+X`), Branch picker (`git-branch` + searchable local/remote branches + `"Create branch"` + `"Start from origin"` toggle, `Mod+Shift+G`).

### 3.5 `right_panel` (`src/ui/right_panel/`) — Tabbed Inspector & Thread Details

- **Right Panel Tab Strip (`RightPanelTabs`)**:
  - Horizontal scrollable tabs (`36 px` height) with icon, title, close `x` (`Mod+W`), drag-reorder, `+` new tab menu (`Mod+T`: Changes/Diff, Files, Terminal), right-click tab menu (`Close`, `Close others`, `Close to right`, `Close all`).
  - **Tab Kind 1 — `DiffPanel` (`Mod+D`)**:
    - Subheader: Scope selector (`Working tree`, `Branch vs <base>`, `Turn #N checkpoint`, `Tool call diff`), Repo selector (if multi-repo), Layout toggle (`rows-3` Stacked vs `columns-2` Split), File tree toggle (`folder-tree`), Hide test files (`flask-conical-off`), Wrap lines (`text-wrap`), Collapse/Expand all (`chevrons-down-up`/`chevrons-up-down`), Refresh (`refresh-cw`), summary `+add -del` stat.
    - Body: Optional left diff file tree (`220 px`, status letters `A`/`M`/`D`/`R`/`?` + stats) + virtualized `rune_kit::DiffView` per file with sticky file header (collapse chevron, file icon, path, `+N -M`, copy path, open file, stage/unstage, inline review comment button).
  - **Tab Kind 2 — `FileExplorerPane` & `FilePreviewPanel` (`Mod+P`)**:
    - Workspace tree (`rune_kit::Tree`, `.gitignore` dimmed, git status indicators, right-click `Copy path`, `Copy relative path`, `Add to chat`, `Open in editor`).
    - File preview tab: Breadcrumb path, line reveal highlight, syntax-highlighted read-only or editable source (`rune_kit::Markdown` for `.md` toggleable Raw/Preview, image viewer with zoom, table viewer for CSV/TSV, binary hex/metadata fallback).
  - **Tab Kind 3 — Side-Chat / Subagent Thread Tab**: Embedded compact `MessagesTimeline` + composer (or `ProviderSubagentBar`) plus `"Open in main view"` button.
  - **Tab Kind 4 — Terminal / PR / Issue Tabs**: Split terminal pane or PR detail tabs (`Summary`, `Guide`, `Timeline`, `Code`) / Issue detail panel.
- **Thread Details Panel (`280 px` inline right of chat lane, or popover via `Mod+Shift+B`)**:
  - Card container (`bg: surface`, `border`, `radius: 12px`, scrollable), right-click configures visible sections:
  - **Workspace**: Environment/Worktree selector (`BranchToolbar` panel layout), `Open in <Editor>` split button (`code-2`, `Mod+O`), `Project Scripts` (`play` Run / dropdown of `t3.json` scripts + Add/Edit/Delete script dialog).
  - **Version Control**: Branch selector, Linked PR rows (state icon, `#123`, title, checks status), `GitActionsControl` (changed files count + `+add -del` clicking opens Diff tab; primary stacked action `Commit` / `Commit & Push` / `Create PR` / `Pull` / `Push` with commit message dialog).
  - **Agent Tasks**: Live checklist of current plan/todo items (`circle`, `loader-2`, `circle-check` emerald).
  - **Lineage & Side Chats**: Parent link + child subagents/side-chats list.
  - **Usage & Context**: Session token count + USD estimate, **Context Window progress bar** (used / max tokens + `%`, amber at `>= 80%`, red at `>= 95%`).
  - **Machine Load**: Compact CPU %, RAM used/total, Disk free indicators with warning highlight under pressure.

### 3.6 `terminal` (`src/ui/terminal/`) — Integrated Bottom PTY Drawer

- **Drawer Header (`32 px`):** Top resize drag handle (`4 px` hit target, `ns-resize` cursor), terminal tab strip (`terminal-square` icon + label + running indicator + close `x`), right toolbar buttons: New terminal (`plus`, `Mod+N`), Split horizontal (`square-split-horizontal`, `Mod+D`), Split vertical (`square-split-vertical`, `Mod+Shift+D`), Clear (`trash-2`), Close drawer (`x`, `Mod+J`).
- **Terminal Viewport**: Custom Rune monospace cell-grid canvas/rows fed by `TerminalManager` (`portable-pty` + `vt100`), rendering exact 16-color ANSI palette (§1.6), theme `terminalBackground`/`terminalForeground`/`terminalCursor`/`terminalSelection`, clickable file-path & URL links, copy/paste (`Ctrl+Shift+C`/`V` or context menu), and right-click `"Add to chat"` pushing selected lines into `ComposerPendingTerminalContexts`.

### 3.7 `overlays` (`src/ui/overlays/`) — Command Palette, Settings, Usage & Dialogs

- **Command Palette (`Mod+K` / `Mod+P` / `Mod+Shift+F`)**:
  - Centered glass modal (`620 px`), search input with mode pill (`Commands`, `Files`, `Search in project`), grouped list with icons + right-aligned `Kbd` shortcuts, footer legend (`↑ ↓ Navigate`, `Enter Select`, `Backspace Back`, `Esc Close`).
  - Built-in views/submenus: Recent Threads, Thread Actions (pin/settle/snooze/rename/archive), Projects (`New thread in…`, `Add project` local path browser/picker), `Change theme` (`Mod+Alt+A`, live preview swatches of all 6 themes + Light/Dark/System), `Settings` items, Quick File Open (`Mod+P`), Project Content Grep (`Mod+Shift+F`).
- **Settings Modal (`AppRouteModal`)**:
  - Left `SettingsSidebarNav` (`240 px`) with live `/` search box + **5 navigation groups**:
    1. *(Preferences)*: General, Appearance, Chat, Diffs & pull requests, Keybindings, Voice, SnapShots.
    2. **Agents**: Providers, Threads, Browser, Devices, Scheduled tasks.
    3. **Code**: Projects, Source control & issues, Worktrees.
    4. **Connections**: Environments, Sharing & access, Secrets.
    5. *(More)*: Maintenance (incl. Diagnostics), Labs, About (incl. Licenses), Archive.
  - **Key MVP Settings Pages to implement completely:**
    - `Appearance`: Appearance mode (`System`/`Light`/`Dark`), Theme picker cards with preview circles (Stock, T3 Chat, Grove, Ocean, Ember, Iris), Contrast slider (`50–200%`), Glass opacity slider (`40–100%`), Chat width (`Comfortable`/`Wide`/`Full`), Typography (Sans/Code/Terminal font families & sizes, font smoothing).
    - `General` & `Chat`: Send shortcut (`Enter` / `Mod+Enter` / `Mod+Enter multiline`), Follow-up behavior (`Queue` / `Steer`), Tool call visibility (`Show all` / `Hide successful` / `Hide all` / `Zen`), Effort display (`Label` / `Bars`), Timestamp format (`Locale` / `12h` / `24h`), Sidebar mode (`Inbox` / `Project folders`), Auto-settle days (`1–90`), Default editor.
    - `Diffs & PRs`: Diff layout (`Stacked` / `Split`), Diff color scheme (`Red-Green` / `Blue-Orange`).
    - `Providers`: Cards for Codex, Claude Code, Pi, Agy, Fx (+ ACP/custom) showing status dot (`Ready`/`Warning`/`Error`/`Not installed`), binary path, version, auth status, default model, runtime-mode limits, and model visibility/favorites.
    - `Projects`: Registered projects list, workspace root, default env mode (`Local`/`Worktree`), `t3.json` scripts editor, custom icon/color, remove/archive.
    - `Keybindings`: Searchable table of all commands, current chord `Kbd`, interactive key recorder, reset to default.
    - `Archive`: Archived threads list with Unarchive & Delete actions.
- **Usage Modal (`Mod+U`)**:
  - Header controls: Metric segmented toggle (`Cost` `c` / `Tokens` `t` / `Limits` `l`), Period selector (`Day` `Mod+Shift+1` / `Week` `2` / `Month` `3` / `Quarter` `4`), Refresh.
  - Summary KPI cards (Total Spend USD, Total Tokens, Input/Output/Cache breakdown), Provider Share Bar, Daily/Hourly bar chart, Model breakdown table, Provider Usage Limits meters.
- **Confirmation & Utility Dialogs**: `ConfirmDialog` (delete thread, revert checkpoint, discard draft, force-stop), `CustomSnoozeDialog` (date/time picker + indefinite), `AddProjectDialog` (native folder picker via `rfd` + path input), `SavePlanDialog`, `CommitDialog`, `ExpandedImageDialog`.

### 3.8 Complete Default Keyboard Shortcuts (`packages/shared/src/keybindings.ts`)

(`Mod` = `Ctrl` on Windows/Linux, `Cmd` on macOS)

| Shortcut | Command | `when` Clause |
|---|---|---|
| `Mod+B` | `sidebar.toggle` | *(always; yields to rich bold only with selection)* |
| `F6` / `Mod+F6` | `workspace.focusNext` | *(always)* |
| `Shift+F6` / `Mod+Shift+F6` | `workspace.focusPrevious` | *(always)* |
| `Mod+[` / `Mod+]` | `navigation.back` / `navigation.forward` | `!terminalFocus` |
| `Mod+K` | `commandPalette.toggle` | `!terminalFocus` |
| `Mod+P` | `filePicker.toggle` | `!terminalFocus` |
| `Mod+Shift+F` | `projectSearch.toggle` | `!terminalFocus` |
| `Mod+U` | `usage.open` | `!terminalFocus` |
| `Mod+N` / `Mod+Shift+O` | `chat.new` | `!terminalFocus` |
| `Mod+Shift+N` | `chat.newLocal` | `!terminalFocus` |
| `Mod+Alt+N` | `chat.newWithoutProject` | `!terminalFocus` |
| `Mod+F` | `chat.find` | `!terminalFocus && !previewFocus` |
| `Mod+D` | `diff.toggle` | `!terminalFocus` |
| `Mod+J` | `terminal.toggle` | *(always)* |
| `Mod+Alt+B` | `rightPanel.toggle` | *(always)* |
| `Mod+Alt+E` | `rightPanel.toggleMaximized` | *(always)* |
| `Mod+Shift+B` | `threadPanel.toggle` | `!terminalFocus` |
| `Mod+T` | `rightPanel.new` | `rightPanelOpen && !terminalFocus` |
| `Mod+W` | `rightPanel.close` | `!terminalFocus` |
| `Mod+Shift+T` | `view.reopenClosed` | *(always)* |
| `Mod+D` / `Mod+Shift+D` | `terminal.split` / `terminal.splitVertical` | `terminalFocus` |
| `Mod+N` / `Mod+W` | `terminal.new` / `terminal.close` | `terminalFocus` |
| `Ctrl+Alt+[` / `Ctrl+Alt+]` | `terminal.previous` / `terminal.next` | `terminalFocus && !isMac` |
| `Mod+Shift+M` | `modelPicker.toggle` | `!terminalFocus` |
| `Mod+Shift+E` | `composer.effort` | `!terminalFocus` |
| `Mod+Shift+A` | `composer.mode` (permissions) | `!terminalFocus` |
| `Mod+Shift+H` | `composer.host` | `!terminalFocus` |
| `Mod+Shift+X` | `composer.workspace` | `!terminalFocus` |
| `Mod+Shift+G` | `composer.branch` | `!terminalFocus` |
| `Mod+Shift+L` | `composer.previousWorktree` | `!terminalFocus` |
| `Mod+S` | `composer.stash` | `!terminalFocus` |
| `Mod+Enter` | `composer.sendAlternate` / `sendBackground` | `composerFocus && (turnRunning \| draftThreadRoute)` |
| `Mod+Shift+Enter` | `thread.steerQueuedMessage` | `!terminalFocus` |
| `Alt+ArrowUp` | `thread.editQueuedMessage` | `composerFocus` |
| `Mod+O` | `editor.openFavorite` | *(always)* |
| `Mod+Shift+[` / `Mod+Shift+]` | `thread.previous` / `thread.next` | *(always)* |
| `Mod+1` .. `Mod+9` | `thread.jump.1..9` / `modelPicker.jump.1..9` | `!modelPickerOpen` / `modelPickerOpen` |
| `Mod+Shift+S` / `Mod+Shift+P` | `thread.settle` / `thread.pin` | `!terminalFocus` |
| `Mod+Shift+C` | `thread.copyReference` | `!terminalFocus` |
| `Mod+Z` | `thread.undo` | `!terminalFocus && !editableFocus` |
| `Mod+Alt+A` | `theme.select` | `!terminalFocus` |
| `Mod+Alt+Shift+A` | `appearance.cycle` | `!terminalFocus` |
| `C` / `T` / `L` | `usage.cost` / `usage.tokens` / `usage.limits` | `usagePageOpen` |
| `Mod+Shift+1..4` | `usage.period.day/week/month/quarter` | `usagePageOpen` |

---

## 4. Visual Parity Scene Checklist (`--scene <name>`)

`src/bin/r4code.rs` MUST support `--scene <name>` combined with Rune's headless snapshot flags:

```powershell
r4code.exe --snap out/<scene>-<theme>.png --size 1440x900 --scale 2 --theme <dark|light> --settle --scene <name>
```

All 10 deterministic scenes below MUST render from in-memory fixture state (zero network, zero external CLI calls, fixed timestamp `2026-11-28T12:00:00Z`) so our visual verifier can diff every screen in both Dark and Light themes against `T3 Code (Nightly).exe`.

| # | `--scene` Name | Fixture State & Required Visible Elements | Visual Audit Assertions |
|---|---|---|---|
| 1 | `empty-welcome` | No registered projects, sidebar open (`256px`) with empty search + `"Add project"`, main canvas showing `NoProjectsHero` (`"What should we work on?"`, primary `+ Add project` + outline `Start without a project`). | True black `#000` canvas & sidebar in dark (`#fcfcfc`/`#fafafa` light), centered hero balance, crisp 1px borders, Windows titlebar height `52px`. |
| 2 | `active-chat-dark` | Stock Dark, 3 projects, sidebar showing Pinned (`1`), Active (`4` with `Working`, `Completed`, `Failed`, `Awaiting Input` pills + PR `#142` badge + running terminal icon), Settled (`2`). Active thread with 2 user bubbles, rich assistant markdown (headings, bullet list, GFM table, Rust fenced code block with syntax highlighting & header bar), collapsible tool-call Work Log (`Read`, `Edit`, `Bash` with stdout), 1 queued dashed bubble, populated composer with model pill (`Claude Sonnet 4.6 · High`), permissions chip, and context strip (`Local · main`). | Canvas `#000`, composer `#111`, user bubble `#141414`, accent `#346bf1`, `736px` centered chat lane, readable muted metadata `#818181`, zero text clipping or overlap. |
| 3 | `active-chat-light` | Identical fixture to `active-chat-dark` rendered with `--theme light`. | Canvas `#fcfcfc`, sidebar `#fafafa`, user bubble `#f4f4f5`, primary `#1b4ed8`, borders `#e4e4e7`, high-contrast `#27272a` text, readable status pills. |
| 4 | `approval-and-plan` | Active thread displaying: (a) inline `TimelinePendingApprovalRow` (`Command approval`: `cargo test --workspace`, amber `Waiting for approval`, `Approve once` / `Approve for session` / `Decline` buttons), (b) `ProposedPlanCard` (expanded markdown plan with `Copy` / `Save` / `Implement plan` CTA), (c) `ComposerPendingUserInputPanel` (question `1 of 2`, 3 radio options with `1`/`2`/`3` key badges + custom input + `Next question` button), (d) subagent delegation card in timeline. | Amber `#fe9a00`/`#ffb900` approval accent, indigo `#6366f1`/`#a5b4fc` input badge, violet `#8b5cf6`/`#c4b5fd` plan badge, clean card borders & spacing without crowding composer. |
| 5 | `diff-and-details` | Active thread with **Inline Thread Details (`280px`)** open (Workspace, Open In, 2 Project Scripts, Branch `feat/rune-ui`, PR `#142 Open`, `+84 -19`, 3 Agent Tasks, Usage `$0.42`, Context Window `68%`, Machine Load CPU/RAM/Disk) AND **Right Panel (`540px`)** open on `Changes` (`DiffPanel`) showing diff file tree (`3` files `M`/`A`/`D`) + syntax-highlighted unified/split diff with green/red lines. | Exact column proportions (`256px` sidebar + chat + `280px` details + `540px` right panel or responsive fit), crisp emerald/red diff fills, tabular numbers on stats. |
| 6 | `files-and-terminal` | Active thread with **Right Panel** open on `Files` tab (tree expanded 2 levels + `src/main.rs` preview tab active with highlighted reveal line) AND **Bottom Terminal Drawer (`260px`)** open with 2 terminal tabs (one split horizontally showing colored ANSI `cargo test` pass output + shell prompt). | Terminal ANSI palette readability, drag-resize handles visible on hover/border, composer stays above terminal drawer without overlapping header. |
| 7 | `command-palette` | Active chat dimmed behind glass scrim (`dialogScrim`), centered `CommandPalette` (`620px`) open with query `"diff"`, showing grouped results (`Commands`, `Recent Threads`, `Files`, `Settings`) with icons, matched bold substrings, right-aligned `Kbd` badges, and footer keyboard legend. | Proper modal centering, backdrop dim, highlighted active row contrast, crisp `Kbd` pills. |
| 8 | `settings-appearance` | `Settings` modal open on `/settings/appearance` with left `240px` `SettingsSidebarNav` (all 5 groups visible, `Appearance` active), right scroll pane showing Appearance mode segmented control (`System`/`Light`/`Dark`), all **6 theme cards** (`Stock`, `T3 Chat`, `Grove`, `Ocean`, `Ember`, `Iris`) with accurate color swatch circles, Contrast & Glass sliders, Chat width selector, and Typography size controls. | Swatch circles match §1 exact hexes, clean card grouping, aligned sliders and switches. |
| 9 | `usage-view` | `Usage` modal (`Mod+U`) open showing `Cost` / `Tokens` / `Limits` segmented toggle, `Week` period selected, KPI summary cards (`$18.42`, `4.2M tokens`, `62% cached`), provider share bar (Claude / Codex / Pi), 7-day bar chart, model breakdown table, and quota limit progress bars. | Tabular-nums alignment across tables & KPIs, clean bar chart proportions, zero overflow. |
| 10 | `sidebar-folders` | Sidebar switched to **Project-Folder ("Boring") mode** with 3 expanded project folders (showing colored monograms, 6-thread cap + `"Show more"` link), active thread search filter `"oauth"` highlighting match snippets, and open `ModelPicker` popover in composer showing provider rail, model list, Effort column, and 4-way Permissions segmented toggle. | Monogram legibility, search highlight contrast (`#8c6c1f`/`#ffde8b`), multi-column model picker alignment. |
