# XELOXY skill inventory

This is the inventory required by V2-B1. It lists every skill installed on
this machine, read from the real `SKILL.md` files rather than from memory. It
is the basis for the installation decision (V2-B2), the bundled set (V2-B3),
the skills that cannot be migrated (V2-B4) and the licence audit (V2-F4).

## Summary

| Source | Directory | Skills |
| --- | --- | --- |
| XELOXY | `E:\XeloxyGameFactory\.opencode\skills` | 3 |
| AGENTS | `C:\Users\Sajjad\.agents\skills` | 154 |
| OPENCODE | `C:\Users\Sajjad\.config\opencode\skills` | 179 |
| Total | | 336 |

Every directory contains a `SKILL.md`. One name, `humanizer`, appears in both
AGENTS and OPENCODE; it is counted twice in the table above and once as a
unique skill. `E:\Xeloxy Game Factory\.opencode\skills` (with a space) does not
exist; the XELOXY directory is `E:\XeloxyGameFactory` (no space).

## Method

Each `SKILL.md` was read for its frontmatter `name` and `description`. The
description below is truncated to about 120 characters. "Supporting folders"
lists the subdirectories present beside the `SKILL.md`; a dash means the skill
is a single file. "Dependencies" names an external tool, API, runtime or data
set the description mentions; a dash means none was stated. No script was
executed and no network call was made while taking the inventory.

## Classification

The columns the directive asks for are encoded as follows, so the tables stay
readable at this size.

- **Compatibility** — `C` compatible (instructions and references only), `A`
  adaptable (needs a tool, runtime, API or browser the app can provide), `U`
  unsupported here (needs a platform or service XELOXY does not have).
- **Permissions** — `none`, `tool` (local command or script), `api` (network
  service), `browser` (drives a browser), `cloud` (hosted platform).
- **Installation** — `copy` (SKILL.md and references), `copy+scripts` (also
  the scripts folder), `bundle` (needs an external runtime bundled too).
- **State** — `installed` for every row: all of these are on this machine now.
  Whether each one is bundled into XELOXY is decided in V2-B3.

The class code in each row is `compatibility/permissions/installation`. For
example `C/none/copy` means compatible, no permissions, copy the file.

## XELOXY skills (3)

| Skill | Description | Supporting folders | Dependencies | Class |
| --- | --- | --- | --- | --- |
| opencode-compaction-loop | Diagnose and repair OpenCode/OpenWork sessions stuck in an endless compaction loop | — | OpenCode/OpenWork | A/tool/copy |
| pdf-attachment-text-conversion | Convert attached PDFs to text so vision-model image limits stop rejecting requests | scripts | PDF text conversion | A/tool/copy+scripts |
| reacher-email-verification | Verify lead email lists against the local Reacher backend and produce XLSX deliverables | — | Reacher (Docker backend) | A/api/copy |

## AGENTS skills (154)

| Skill | Description | Supporting folders | Dependencies | Class |
| --- | --- | --- | --- | --- |
| algorithmic-art | Creating algorithmic art using p5.js with seeded randomness and interactive parameter exploration | templates | p5.js | A/tool/copy+scripts |
| algorithmic-color-palette | Derive a full UI palette from one or two brand colours | — | — | C/none/copy |
| android-design-guidelines | Material Design 3 and Android platform guidelines | rules | Jetpack Compose / XML | C/none/copy |
| android-native-dev | Android native application development and UI design guide | references | Kotlin/Compose | C/none/copy |
| app-shell | Top bar, sidebar rail, app launcher, tenant and environment cue, status bar | — | — | C/none/copy |
| audit | Audit a project for slop with a bundled deterministic detector | references, scripts | bundled detector script | A/tool/copy+scripts |
| authentic-product-representation | Product visuals must show the real product with real data | — | — | C/none/copy |
| awesome-agent-skills | Search and install agent skills from the VoltAgent catalog | catalog | VoltAgent catalog; npx skills | A/tool/copy |
| banner-design | Design banners for social media, ads, website heroes and print | references | — | C/none/copy |
| baseline-ui | Quickly deslop UI code by fixing spacing, hierarchy, typography and layout | — | — | C/none/copy |
| better-design | Build and review production interfaces with the Better Design MCP | agents | Better Design MCP | A/api/copy |
| brand | Brand voice, visual identity, messaging frameworks and asset management | references, scripts, templates | — | C/none/copy+scripts |
| brand-guidelines | Apply Anthropic's official brand colors and typography | — | Anthropic brand assets | C/none/copy |
| brand-visual-language | Shape language across type, radius and icons carries brand personality | — | — | C/none/copy |
| browse | Drive a real browser through Aside: open, read, click, screenshot | bin, scripts, sections, src, test | Aside browser tool | A/browser/bundle |
| button-states | Rest, hover, active, focus, disabled and loading states | — | — | C/none/copy |
| canvas-design | Create visual art in .png and .pdf documents using design philosophy | canvas-fonts | outputs .png/.pdf | A/tool/copy |
| chatgpt-apps | Build and troubleshoot ChatGPT Apps SDK applications | agents, references, scripts | ChatGPT Apps SDK + MCP | A/api/copy+scripts |
| clone-website | Rebuild a live web page 1:1 from measurement into Figma, Penpot or code | — | Figma / Penpot | A/browser/copy |
| color-expert | Color naming, theory, spaces, conversions and accessibility | evals, references, scripts | — | C/none/copy+scripts |
| color-mode-and-theme | Light, dark or both, and when a theme selector is worth it | — | — | C/none/copy |
| component-canvas | Full-screen interactive canvas to explore UI components and variants | — | — | C/none/copy |
| component-family-consistency | Buttons, inputs, badges and pills share radius, colour and spacing | — | — | C/none/copy |
| coordinated-data-views | Show a table and its map, diagram, timeline or chart together | — | — | C/none/copy |
| create-canvas | Build a freeform canvas to explore, compare and iterate | — | — | C/none/copy |
| create-design-md | Create or update a DESIGN.md from a repository or public website | — | — | C/none/copy |
| data-display-and-selection | View modes, row selection, mass actions, sorting, filters and search | — | — | C/none/copy |
| dembrandt | Route a UI task through brand, tokens, layout, components, polish and accessibility | — | Dembrandt | A/tool/copy |
| design | Brand identity, design tokens, UI styling, logo generation and more | data, references, scripts | Gemini, Atlas Cloud | A/cloud/copy+scripts |
| design-consultation | Understand a product, research the landscape and propose a design system | sections | — | C/none/copy |
| design-md | Analyze Stitch projects and synthesize a semantic design system | examples | Google Stitch | A/api/copy |
| design-review | Designer's eye QA for visual inconsistency and AI slop patterns | sections | — | C/none/copy |
| design-system | Token architecture, component specifications and slide generation | data, references, scripts, templates | — | C/none/copy+scripts |
| design-taste-frontend | Anti-slop frontend skill for professional company websites | assets, library, references, scripts | tasteskill 2.5.1 | A/tool/copy+scripts |
| design-workflow | Mandatory entry point for any design task | — | — | C/none/copy |
| domain-expert-configuration | Settings for experts who are not developers | — | — | C/none/copy |
| editor | Understand, generate and edit footage with Diffusion Studio | references | Diffusion Studio | A/tool/copy |
| elevation-and-depth | Shadows and layering that lift elements above the surface | — | — | C/none/copy |
| enhance-prompt | Turn vague UI ideas into polished, Stitch-optimized prompts | references | Google Stitch | A/api/copy |
| environment-discovery | Discovery step before installing or configuring any tool or dependency | — | — | C/none/copy |
| extract-design | Extract colours, typography and tokens from a live website with Dembrandt | — | Dembrandt; live site | A/browser/copy |
| figma-generate-design | Translate an application page into Figma using design system components | agents, assets | Figma (use_figma) | A/api/copy |
| figma-implement-design | Translate Figma designs into production-ready application code | agents, assets | Figma | A/api/copy |
| figma-use | Prerequisite for every use_figma tool call | agents, assets, references | Figma MCP | A/api/copy |
| find-skills | Help users discover and install agent skills | — | — | C/none/copy |
| fixing-accessibility | Audit and fix HTML accessibility issues | — | HTML/ARIA | C/none/copy |
| fixing-metadata | Audit and fix HTML metadata and social share previews | — | — | C/none/copy |
| fixing-motion-performance | Audit and fix animation performance issues | — | — | C/none/copy |
| form-design | Helper text, placeholders, validation and submit behaviour | — | — | C/none/copy |
| frontend-design | Distinctive, intentional visual design for new or reshaped UI | — | — | C/none/copy |
| frontend-design-review | Review and create production-grade frontend interfaces | references | — | C/none/copy |
| frontend-dev | Premium UI, cinematic animation, AI media and persuasive copy | canvas-fonts, references, scripts, templates | AI media generation | A/cloud/copy+scripts |
| general-video | Author or edit a custom HyperFrames composition | scripts, sub-agents | HyperFrames; BRIEF.md | A/tool/copy+scripts |
| generate-ui-from-brand | From a URL or DESIGN.md to tokens, decisions and a UI spec | — | — | C/none/copy |
| gepeto | Build 1-click launchers and apps with launchers built in using Pinokio | — | Pinokio | A/tool/copy |
| gestalt-ui-organisation | Group controls with Gestalt principles | — | — | C/none/copy |
| global-toolbar-controls | Currency, language, region and unit selectors | — | — | C/none/copy |
| godot-agent-vision | Screenshot CLI and editor viewport bridge for Godot work | references, scripts | Godot; screenshot CLI | A/tool/copy+scripts |
| godot-input-handling | InputMap, InputEvent, controller support and rebinding | references, scripts | Godot | A/tool/copy+scripts |
| godot-platform-mobile | Mobile platforms, touch controls and safe areas | references, scripts | Godot | A/tool/copy+scripts |
| godot-ui-containers | Responsive UI layouts using Container nodes | references, scripts | Godot | A/tool/copy+scripts |
| godot-ui-theming | UI themes using Theme resources and StyleBoxes | references, scripts | Godot | A/tool/copy+scripts |
| hig-components-content | Apple HIG for content display components | references | Apple HIG | C/none/copy |
| hig-components-controls | Apple HIG for selection and input controls | references | Apple HIG | C/none/copy |
| hig-components-dialogs | Apple HIG for alerts, sheets and popovers | references | Apple HIG | C/none/copy |
| hig-components-layout | Apple HIG for layout and navigation components | references | Apple HIG | C/none/copy |
| hig-components-menus | Apple HIG for menus and buttons | references | Apple HIG | C/none/copy |
| hig-components-search | Apple HIG for search fields and path controls | references | Apple HIG | C/none/copy |
| hig-components-status | Apple HIG for progress and status UI | references | Apple HIG | C/none/copy |
| hig-components-system | Apple HIG for widgets and system experiences | references | Apple HIG | C/none/copy |
| hig-foundations | Apple HIG design foundations | references | Apple HIG | C/none/copy |
| hig-inputs | Apple HIG for input methods and gestures | references | Apple HIG | C/none/copy |
| hig-patterns | Apple HIG interaction and UX patterns | references | Apple HIG | C/none/copy |
| hig-platforms | Apple HIG for platform-specific design | references | Apple HIG | C/none/copy |
| hig-project-context | Create a shared Apple design context document | — | shared HIG context doc | C/none/copy |
| hig-technologies | Apple HIG for Apple technology integrations | references | Apple HIG | C/none/copy |
| humanizer | Rewrite AI-sounding text so it reads like the writer | .claude-plugin, .cursor-plugin, .git, .github, agents, scripts | duplicate with OPENCODE | C/none/copy+scripts |
| hyperframes | Mandatory entry point for any video or motion request | references | HyperFrames | A/tool/copy |
| hyperframes-animation | Atomic motion rules, scene blueprints and runtime adapters | adapters, blueprints, examples, rules, scripts, transitions | HyperFrames | A/tool/copy+scripts |
| hyperframes-audio | Mix audio already placed in a HyperFrames composition | references, scripts | HyperFrames | A/tool/copy+scripts |
| hyperframes-cli | The HyperFrames CLI development loop | references | HyperFrames CLI | A/tool/copy |
| hyperframes-core | The HyperFrames composition contract | references, scripts | HyperFrames | A/tool/copy+scripts |
| hyperframes-creative | Non-animation creative direction for HyperFrames videos | frame-presets, palettes, references, scripts, templates | HyperFrames | A/tool/copy+scripts |
| hyperframes-keyframes | Punch-ins, reframes, camera moves and keyframes | agents, references | HyperFrames | A/tool/copy |
| hyperframes-registry | Install, discover and wire registry blocks | examples, references | HyperFrames | A/tool/copy |
| improve-ui | Audit a product surface and write self-contained implementation plans | agents, references | — | C/none/copy |
| information-architecture | Naming, navigation and a UI that mirrors the data model | — | — | C/none/copy |
| ios-application-dev | iOS application development with UIKit, SnapKit and SwiftUI | references | UIKit/SnapKit/SwiftUI | C/none/copy |
| ios-design-guidelines | Apple HIG for iPhone | rules | Apple HIG; SwiftUI/UIKit | C/none/copy |
| ipados-design-guidelines | Apple HIG for iPad | rules | Apple HIG | C/none/copy |
| karpathy-guidelines | Behavioral guidelines to reduce common LLM coding mistakes | — | — | C/none/copy |
| layout-paradigms-and-consistency | Choose a layout paradigm and reuse it across screens | — | — | C/none/copy |
| loading-states-and-perceived-performance | Spinners, skeletons and staggered reveals | — | — | C/none/copy |
| macos-design-guidelines | Apple HIG for Mac | rules | Apple HIG; SwiftUI/AppKit | C/none/copy |
| marketing-vs-product-system | One token layer for a marketing site and its product | — | — | C/none/copy |
| media-use | Agent Media OS for every media need in a HyperFrames project | audio, luts, references, scripts | HyperFrames | A/tool/copy+scripts |
| micro-interactions | Small purposeful animations for interactive feedback | — | — | C/none/copy |
| modal-and-overlay-patterns | Modals, drawers, bottom sheets and popovers | — | — | C/none/copy |
| modular-scale-typography | Ratio-based type scale | — | — | C/none/copy |
| motion-and-storytelling | Disney's animation principles applied to UI motion | — | — | C/none/copy |
| nielsen-usability-heuristics | Nielsen's 10 usability heuristics | — | — | C/none/copy |
| notifications-and-recovery | Toasts, inline errors, banners and recovery paths | — | — | C/none/copy |
| operational-expert-tool-ui | Dense, status-at-a-glance UI for specialists | — | — | C/none/copy |
| performance-and-web-vitals | Lighthouse audits and Core Web Vitals | — | Lighthouse | A/tool/copy |
| pinokio | Discover, launch and use apps and tools | — | Pinokio | A/tool/copy |
| plan-design-review | Designer's eye plan review | sections | gstack | C/none/copy |
| react-vite-dashboard | Convert Stitch designs into React + Vite dashboards | — | React/Vite, TanStack Query, Stitch | A/tool/copy |
| real-world-metaphors | Cards, drawers and carousels borrowed from the physical world | — | — | C/none/copy |
| redesign-screen | Redesign a screen from patterns real apps ship | assets, references, scripts | — | C/none/copy+scripts |
| remotion | Generate walkthrough videos from Stitch projects | examples, resources, scripts | Remotion; Stitch | A/tool/copy+scripts |
| repeated-component-alignment | Cards, rows and tiles stay aligned when content varies | — | — | C/none/copy |
| responsive-paradigms | Mobile, tablet and desktop are different paradigms | — | — | C/none/copy |
| screenshot | Capture a desktop or system screenshot | agents, assets, scripts | screenshot tool | A/tool/copy+scripts |
| scroll-areas | Avoid inner scroll containers | — | — | C/none/copy |
| search | Better results from every Mobbin search | — | Mobbin | A/api/copy |
| semantic-html-and-seo | Semantic HTML5, SEO basics and progressive enhancement | — | — | C/none/copy |
| shadcn-ui | Integrate and build applications with shadcn/ui | examples, resources, scripts | shadcn/ui | A/tool/copy+scripts |
| site-md | Synthesize a project constitution into SITE.md | — | Stitch | A/api/copy |
| sizing-units | rem, px and relative units for each kind of value | — | — | C/none/copy |
| slides | Strategic HTML presentations with Chart.js | references | Chart.js | A/tool/copy |
| status-colors-and-errors | Few semantic colours, each meaning one thing | — | — | C/none/copy |
| sticky-and-fixed-elements | Sticky headers, bottom toolbars and pinned rows | — | — | C/none/copy |
| stitch-code-to-design | Move existing web apps into Stitch | — | Google Stitch | A/api/copy |
| stitch-extract-design-md | Extract a design system from frontend source | examples, references | Google Stitch | A/api/copy |
| stitch-extract-static-html | Extract self-contained static HTML from a built app | scripts | Google Stitch | A/api/copy+scripts |
| stitch-generate-design | Generate and edit screens with Stitch MCP | examples, references | Google Stitch | A/api/copy |
| stitch-loop | Iteratively build websites with Stitch | examples, resources | Google Stitch | A/api/copy |
| stitch-manage-design-system | Manage design systems in Stitch | examples, reference | Stitch MCP | A/api/copy |
| stitch-react-components | Convert Stitch designs into modular React components | examples, resources, scripts | Google Stitch; React/Vite | A/api/copy+scripts |
| stitch-react-native | Convert Stitch HTML designs into React Native components | examples, resources, scripts | Google Stitch; React Native | A/api/copy+scripts |
| stitch-upload-to-stitch | Upload local assets to a Stitch project | scripts | Google Stitch | A/api/copy+scripts |
| superdesign | Design on the Superdesign canvas with leading AI models | agents, references | Superdesign canvas | A/cloud/copy |
| surface-separation | Set a surface apart by border, elevation or fill | — | — | C/none/copy |
| tab-navigation | Tabs swap views under a shared context | — | — | C/none/copy |
| taste-design | Semantic design system for Google Stitch | resources | Google Stitch | A/api/copy |
| theme-factory | Style artifacts with a theme | themes | — | C/none/copy |
| tvos-design-guidelines | Apple HIG for Apple TV | rules | Apple HIG | C/none/copy |
| ui-context-and-scope | Breadcrumbs, regions and scope labels | — | — | C/none/copy |
| ui-density | Match information density to platform and user type | — | — | C/none/copy |
| ui-skills-root | Select the smallest useful UI Skills context | — | ui-skills CLI | A/tool/copy |
| ui-styling | Build accessible UIs with shadcn/ui and Tailwind | canvas-fonts, references, scripts | shadcn/ui, Radix, Tailwind | A/tool/copy+scripts |
| ui-ux-pro-max | UI/UX design intelligence for web, mobile and desktop | data, references, scripts | — | C/none/copy+scripts |
| user-flows-and-guided-paths | Guided multi-step paths and wizards | — | — | C/none/copy |
| vercel-composition-patterns | React composition patterns that scale | rules | React | C/none/copy |
| vercel-react-best-practices | React and Next.js performance guidelines | rules | React/Next.js | C/none/copy |
| vercel-react-view-transitions | Native-feeling animations with the View Transition API | references | React View Transition API | C/none/copy |
| visionos-design-guidelines | Apple HIG for Apple Vision Pro | rules | Apple HIG | C/none/copy |
| visual-emphasis-and-hierarchy | Size, colour, weight and position mark what matters | — | — | C/none/copy |
| watch | Watch and understand footage with Diffusion Studio | references | Diffusion Studio | A/tool/copy |
| watchos-design-guidelines | Apple HIG for Apple Watch | rules | Apple HIG | C/none/copy |
| wcag-accessibility | WCAG 2.2 AA compliance | — | — | C/none/copy |
| web-artifacts-builder | Multi-component HTML artifacts with React and Tailwind | scripts | claude.ai HTML artifacts | A/tool/copy+scripts |
| web-design-guidelines | Web platform design and accessibility guidelines | rules | — | C/none/copy |
| winui-app | Modern WinUI 3 desktop applications | agents, assets, references | WinUI 3, C#, Windows App SDK | A/tool/copy |

## OPENCODE skills (179)

The OPENCODE set is largely scientific and research tooling. Most are `C/none/copy`
or `A/tool/copy+scripts`: they are instructions plus references and scripts
around a Python package or a public API. The table lists the dependency so the
installation decision can be made per skill.

| Skill | Description | Supporting folders | Dependencies | Class |
| --- | --- | --- | --- | --- |
| 13c-metabolic-flux | Estimate intracellular metabolic fluxes from carbon-13 isotope tracing | assets, references, scripts | — | A/tool/copy+scripts |
| adaptyv | Design protein characterization experiments with the Adaptyv Foundry API | references | Adaptyv API + Python SDK | A/api/copy |
| aeon | Time series machine learning with scikit-learn compatible APIs | references | aeon Python pkg | A/tool/copy |
| alphagenome | Look up AlphaGenome Atlas effects for GRCh38 variants | references, scripts | AlphaGenome Atlas | A/api/copy+scripts |
| analytical-method-validation | Plan and document validation of analytical procedures | assets, references, scripts | — | C/none/copy+scripts |
| anndata | Handle annotated matrices, .h5ad and Zarr files | references | anndata/scverse | A/tool/copy |
| arbor | Hypothesis tree refinement with repeatable evaluators | references, scripts | Arbor | A/tool/copy+scripts |
| arboreto | Infer gene regulatory networks with GRNBoost2 and GENIE3 | references, scripts | Arboreto GRNBoost2 | A/tool/copy+scripts |
| astropy | Astronomy and astrophysics workflows with Astropy | references | Astropy Python pkg | A/tool/copy |
| autoskill | Detect repeated research workflows from Screenpipe history | references, scripts | Screenpipe | A/tool/copy+scripts |
| benchling-integration | Benchling SDK and REST API integration | references | Benchling SDK + REST API | A/api/copy |
| bgpt-paper-search | Search scientific papers and retrieve claim-level evidence | — | BGPT search | A/api/copy |
| bids | Organize, query and convert BIDS datasets | references, scripts | BIDS tooling | A/tool/copy+scripts |
| biopython | Sequence manipulation, file parsing and phylogenetics | references | Biopython | A/tool/copy |
| bioservices | Python interface to UniProt, KEGG, ChEMBL and other services | references, scripts | bioservices; web APIs | A/api/copy+scripts |
| bulk-rnaseq | Prepare bulk RNA-seq FASTQ and quantification output | references, scripts | Salmon/STAR/featureCounts, nf-core | A/tool/copy+scripts |
| cantera | Cantera homogeneous chemical reactors and ignition delay | assets, references, scripts | Cantera | A/tool/copy+scripts |
| cellprofiler | Reproducible CellProfiler microscopy pipelines | assets, references, scripts | CellProfiler | A/tool/copy+scripts |
| cellxgene-census | Query the CZ CELLxGENE Census | references | CELLxGENE Census API | A/api/copy |
| cirq | Google quantum computing framework | references | Cirq (Google) | A/tool/copy |
| citation-management | Search OpenAlex, PubMed and Google Scholar and format citations | assets, references, scripts | OpenAlex, PubMed, Google Scholar | A/api/copy+scripts |
| clinical-decision-support | Research-only clinical decision-support evaluation | assets, references, scripts | — | C/none/copy+scripts |
| clinical-reports | Safety-bounded draft structures for clinical reports | assets, references, scripts | local checks | C/none/copy+scripts |
| cobrapy | Constraint-based metabolic modeling with COBRApy | references | COBRApy | A/tool/copy |
| consciousness-council | Multi-perspective council exercise for decisions | references | — | C/none/copy |
| dask | Scale pandas and NumPy beyond memory with Dask | references | Dask | A/tool/copy |
| database-lookup | Query documented public database APIs reproducibly | references | public database APIs | A/api/copy |
| datalad | Retrieve, version and publish scientific datasets | references | DataLad + git-annex | A/tool/copy |
| datamol | Pythonic wrapper around RDKit | references | datamol/RDKit | A/tool/copy |
| deepchem | Molecular property prediction with DeepChem | references, scripts | DeepChem | A/tool/copy+scripts |
| deepspot-m | Virtual spatial transcriptomics from H&E histology | references | DeepSpot-M | A/cloud/copy |
| deeptools | NGS analysis toolkit for BAM to bigWig and QC | assets, references, scripts | deepTools | A/tool/copy+scripts |
| depmap | Cancer Dependency Map release data | references, scripts | DepMap data | A/api/copy+scripts |
| dhdna-profiler | Exploratory rubric for reasoning patterns in text | references | — | C/none/copy |
| diagram-design | Branded architecture and data diagrams as HTML/SVG/PNG | assets, references, scripts | — | C/none/copy+scripts |
| diffdock | Protein-small-molecule binding poses with DiffDock | assets, references, scripts | DiffDock / DiffDock-L | A/tool/copy+scripts |
| dnanexus-integration | Reproducible genomics workloads on DNAnexus | references, scripts | DNAnexus dx CLI, dxpy | A/api/copy+scripts |
| esm | ESM3 generation, ESMC embeddings and ESMFold2 folding | references, scripts | Biohub esm SDK | A/api/copy+scripts |
| etetoolkit | Analyze and visualize phylogenetic trees with ETE 4 | references, scripts | ETE 4 | A/tool/copy+scripts |
| exa-search | Search scientific and technical web content with Exa | references, scripts | Exa search API | A/api/copy+scripts |
| experimental-design | Design experiments before data is collected | references, scripts | — | C/none/copy+scripts |
| exploratory-data-analysis | Bounded local analysis of supported scientific files | assets, references, scripts | local files | C/none/copy+scripts |
| fictiv | Operate Fictiv manufacturing in the browser | references, scripts | Fictiv (browser) | A/browser/copy+scripts |
| flowio | Read and write FCS files with FlowIO | references, scripts | FlowIO | A/tool/copy+scripts |
| flowkit | Flow cytometry analysis with FlowKit | references, scripts | FlowKit | A/tool/copy+scripts |
| fluidsim | Bounded FluidSim CFD simulations | references, scripts | FluidSim | A/tool/copy+scripts |
| folklore-variant-evidence | ClinGen assertions and public variant evidence | references | ClinGen | A/api/copy |
| generate-image | Generate or edit images through the OpenRouter Image API | references, scripts | OpenRouter Image API | A/cloud/copy+scripts |
| geniml | Genomic interval models and set algebra | references, scripts | Geniml | A/tool/copy+scripts |
| genomic-coordinates | Convert intervals between coordinate conventions | references, scripts | — | C/none/copy+scripts |
| genomic-intelligence | Predict regulatory features from DNA sequence | references | hosted model/API | A/cloud/copy |
| geomaster | Geospatial research workflows | references, scripts | — | A/tool/copy+scripts |
| geopandas | GeoPandas vector data workflows | references, scripts | GeoPandas | A/tool/copy+scripts |
| get-available-resources | Detect host CPU, memory, disk and accelerator limits | references, scripts | host introspection | A/tool/copy+scripts |
| gget | Query 20+ bioinformatics resources | references, scripts | gget CLI/Python | A/tool/copy+scripts |
| ginkgo-cloud-lab | Cloud Lab protocols and ordering in the browser | references | Ginkgo Cloud Lab (browser) | A/browser/copy |
| glycoengineering | Analyze and engineer protein glycosylation | references, scripts | — | C/none/copy+scripts |
| gtars | Genomic interval models and set algebra | references, scripts | Gtars | A/tool/copy+scripts |
| histolab | Whole-slide histology tile extraction | references | Histolab | A/tool/copy |
| hugging-science | Discover scientific datasets, models and Spaces | references, scripts | Hugging Face Science | A/api/copy+scripts |
| humanizer | Rewrite AI-sounding text so it reads like the writer | .claude-plugin, .cursor-plugin, .git, .github, agents, scripts | duplicate with AGENTS | C/none/copy+scripts |
| hypogenic | LLM-assisted hypothesis generation from labeled text | assets, references, scripts | HypoGeniC/HypoRefine | A/tool/copy+scripts |
| hypothesis-generation | Evidence-bounded scientific questions and analysis plans | assets, references, scripts | — | C/none/copy+scripts |
| imaging-data-commons | Query and download NCI Imaging Data Commons | references, scripts | NCI IDC API | A/api/copy+scripts |
| infographics | Create and review infographics with Nano Banana 2 | references, scripts | Nano Banana 2 via OpenRouter | A/cloud/copy+scripts |
| iso-standards-readiness | Readiness evidence for ISO management-system standards | assets, references, scripts | — | C/none/copy+scripts |
| lab-hardware-cad | Parametric lab hardware with build123d | assets, references, scripts | build123d | A/tool/copy+scripts |
| labarchive-integration | LabArchives ELN REST-like API and Inventory API | references, scripts | LabArchives API | A/api/copy+scripts |
| lamindb | Biological datasets and models with LaminDB | references | LaminDB | A/tool/copy |
| latchbio-integration | Workflows on Latch with SDK, CLI and Nextflow | references, scripts | Latch SDK + CLI | A/api/copy+scripts |
| latex-posters | Research posters in LaTeX | assets, references, scripts | LaTeX | A/tool/copy+scripts |
| liteparse | Local document and PDF parsing with spatial text | references, scripts | local parser | A/tool/copy+scripts |
| literature-review | Systematic and narrative literature reviews | assets, references, scripts | PubMed/arXiv/Semantic Scholar | A/api/copy+scripts |
| mageck | Pooled CRISPR screen analysis with MAGeCK | references, scripts | MAGeCK | A/tool/copy+scripts |
| marine-carbonate-chemistry | Seawater carbonate chemistry with PyCO2SYS | references, scripts | PyCO2SYS | A/tool/copy+scripts |
| markdown-mermaid-writing | Scientific Markdown and Mermaid diagrams | assets, references, templates | Mermaid | C/none/copy |
| market-research-reports | Evidence-traceable market sizing and forecasts | assets, references, scripts | — | C/none/copy+scripts |
| markitdown | Convert heterogeneous documents to Markdown | references, scripts | Microsoft MarkItDown | A/tool/copy+scripts |
| matchms | Process and search tandem mass spectra | references, scripts | matchms | A/tool/copy+scripts |
| matlab | MATLAB or GNU Octave numerical workflows | assets, references, scripts | MATLAB / GNU Octave | A/tool/copy+scripts |
| matplotlib | Scientific plots with Matplotlib | references, scripts | Matplotlib | A/tool/copy+scripts |
| medchem | Medicinal chemistry filters for compound triage | references, scripts | — | C/none/copy+scripts |
| modal | Serverless Python and GPU on Modal | references | Modal cloud | A/cloud/copy |
| molecular-dynamics | MD simulations with OpenMM and MDAnalysis | references | OpenMM, MDAnalysis | A/tool/copy |
| molfeat | Featurize small molecules with Molfeat | references | Molfeat | A/tool/copy |
| ncats-arax | Bounded biomedical knowledge-graph relationships | references, scripts | NCATS ARAX API | A/api/copy+scripts |
| networkx | Complex networks and graphs with NetworkX | references | NetworkX | A/tool/copy |
| neurokit2 | Physiological time-series workflows with NeuroKit2 | references, scripts | NeuroKit2 | A/tool/copy+scripts |
| neuropixels-analysis | Neuropixels recordings with SpikeInterface | assets, references, scripts | SpikeInterface | A/tool/copy+scripts |
| nextflow | Nextflow DSL2 and nf-core pipelines | references, scripts | Nextflow, nf-core | A/tool/copy+scripts |
| nmrglue | Process 1D NMR free-induction decays | assets, references, scripts | nmrglue | A/tool/copy+scripts |
| nwb-conversion | Convert acquisition data to NWB with NeuroConv | assets, references, scripts | NeuroConv, PyNWB | A/tool/copy+scripts |
| omero-integration | Microscopy workflows against OMERO.server | references, scripts | OMERO (omero-py, CLI) | A/api/copy+scripts |
| onekgpd | Query 1000 Genomes participants and variants | assets, references, scripts | 1000 Genomes data | A/api/copy+scripts |
| ontology-term-resolution | Resolve labels to ontology term IDs | references, scripts | EBI OLS API | A/api/copy+scripts |
| open-notebook | Self-hosted Open Notebook research workflows | references, scripts | self-hosted Open Notebook | A/api/copy+scripts |
| openpiv | Particle Image Velocimetry with OpenPIV | references, scripts | OpenPIV | A/tool/copy+scripts |
| opentrons-integration | Opentrons Protocol API v2 protocols | references, scripts | Opentrons Protocol API v2 | A/tool/copy+scripts |
| optimize-for-gpu | GPU-accelerate scientific Python and verify correctness | references | NVIDIA CUDA/GPU | A/tool/copy |
| pacsomatic | nf-core/pacsomatic PacBio HiFi workflows | references | nf-core/pacsomatic | A/tool/copy |
| paper-lookup | Search 18 scholarly APIs with provenance | references, scripts | 18 scholarly APIs | A/api/copy+scripts |
| paperclip | Search biomedical papers and FDA/PMDA/EMA documents | references | GXL Paperclip API | A/api/copy |
| paperzilla | Read Paperzilla projects and recommendations | references | Paperzilla pz CLI | A/tool/copy |
| parallel-web | Web search, extraction and deep research with Parallel CLI | references | Parallel CLI | A/tool/copy |
| pathml | Computational pathology with PathML | references, scripts | PathML | A/tool/copy+scripts |
| pathogen-variant-surveillance | GenSpectrum LAPIS pathogen surveillance | references, scripts | GenSpectrum LAPIS API | A/api/copy+scripts |
| pathway-enrichment | Pathway and gene-set enrichment analysis | references, scripts | gseapy, MSigDB, GO, KEGG | A/tool/copy+scripts |
| peer-review | Evidence-bounded peer-review drafts | assets, references, scripts | — | C/none/copy+scripts |
| pennylane | Variational quantum circuits with PennyLane | references | PennyLane; PyTorch/JAX | A/tool/copy |
| phylogenetics | MAFFT, IQ-TREE and FastTree trees | references, scripts | MAFFT, IQ-TREE | A/tool/copy+scripts |
| pi-agent | Build with and operate the Pi coding harness | references | Pi harness | A/tool/copy |
| pkpd-modeling | PK/PD modelling and simulation | assets, references, scripts | — | A/tool/copy+scripts |
| polars | High-performance DataFrames with Polars | references | Polars | A/tool/copy |
| polars-bio | Genomic interval operations on Polars DataFrames | references | Polars, polars-bio | A/tool/copy |
| pptx-posters | Editable scientific posters in PowerPoint | assets, references, scripts | .pptx | C/none/copy+scripts |
| primekg | Precision Medicine Knowledge Graph queries | references, scripts | PrimeKG CSV | A/api/copy+scripts |
| primer-design | PCR and RT-qPCR primers with Primer3 | assets, references, scripts | Primer3 | A/tool/copy+scripts |
| protocolsio-integration | protocols.io REST and MCP contracts | assets, references, scripts | protocols.io REST/MCP | A/api/copy+scripts |
| pufferlib | PufferLib reinforcement-learning environments | references, scripts | PufferLib, PuffeRL | A/tool/copy+scripts |
| pybamm | Lithium-ion battery experiments with PyBaMM | assets, references, scripts | PyBaMM | A/tool/copy+scripts |
| pycalphad | CALPHAD equilibria from TDB databases | assets, references, scripts | pycalphad; TDB databases | A/tool/copy+scripts |
| pydeseq2 | Bulk RNA-seq differential expression with PyDESeq2 | references, scripts | PyDESeq2 | A/tool/copy+scripts |
| pydicom | Read, inspect and write DICOM datasets | references, scripts | pydicom | A/tool/copy+scripts |
| pyhealth | Clinical machine-learning pipelines with PyHealth | assets, references | PyHealth | A/tool/copy |
| pylabrobot | Lab-automation resources with PyLabRobot | assets, references, scripts | PyLabRobot | A/tool/copy+scripts |
| pymatgen | Materials structures and computed data with pymatgen | references, scripts | pymatgen | A/tool/copy+scripts |
| pymc | Bayesian models with PyMC | assets, references, scripts | PyMC | A/tool/copy+scripts |
| pymoo | Multi-objective optimization with pymoo | references, scripts | pymoo | A/tool/copy+scripts |
| pyopenms | Mass spectrometry data with pyOpenMS | references, scripts | pyOpenMS | A/tool/copy+scripts |
| pysam | Genomic files with pysam and HTSlib | references, scripts | pysam/HTSlib | A/tool/copy+scripts |
| pytdc | Therapeutics Data Commons with PyTDC | references, scripts | PyTDC | A/tool/copy+scripts |
| pytorch-lightning | Scalable training with PyTorch Lightning | references, scripts | PyTorch Lightning | A/tool/copy+scripts |
| pyzotero | Zotero libraries with pyzotero | references | pyzotero; Zotero API | A/api/copy |
| qiime2-amplicon | 16S amplicon reads into QIIME 2 ASVs | references, scripts | QIIME 2 | A/tool/copy+scripts |
| qiskit | Quantum circuits with Qiskit and IBM Runtime | references, scripts | Qiskit, IBM Quantum Runtime | A/api/copy+scripts |
| qutip | Quantum-system models with QuTiP 5 | references, scripts | QuTiP 5 | A/tool/copy+scripts |
| rdkit | Cheminformatics toolkit | references, scripts | RDKit | A/tool/copy+scripts |
| relion | RELION single-particle cryo-EM refinement | references, scripts | RELION | A/tool/copy+scripts |
| relsa-severity-assessment | Multivariate severity assessment for animal studies | assets, references, scripts | — | C/none/copy+scripts |
| research-grants | Research proposal preparation and review | assets, references | — | C/none/copy |
| research-lookup | Compile scholarly evidence for a manuscript | references, scripts | scholarly APIs | A/api/copy+scripts |
| rowan | Cloud molecular modeling with Rowan | references | Rowan platform + Python API | A/cloud/copy |
| scanpy | Single-cell RNA-seq analysis with Scanpy | assets, references, scripts | Scanpy | A/tool/copy+scripts |
| scholar-evaluation | Qualitative review of scholarly works | assets, references, scripts | — | C/none/copy+scripts |
| scientific-brainstorming | Evidence-aware scientific ideation | references, scripts | — | C/none/copy+scripts |
| scientific-critical-thinking | Evaluate scientific claims and evidence quality | references | — | C/none/copy |
| scientific-schematics | Scientific diagram drafts with Nano Banana 2 | references, scripts | Nano Banana 2, Gemini 3.7 Flash | A/cloud/copy+scripts |
| scientific-slides | Slide decks for research talks | assets, references, scripts | PowerPoint | A/tool/copy+scripts |
| scientific-visualization | Publication-ready scientific figures | assets, references, scripts | Matplotlib/Seaborn/Plotly | A/tool/copy+scripts |
| scientific-writing | Draft and audit scientific manuscripts | assets, references, scripts | — | C/none/copy+scripts |
| scikit-bio | Sequence analysis and diversity metrics | references | scikit-bio | A/tool/copy |
| scikit-learn | Machine learning in Python | references, scripts | scikit-learn | A/tool/copy+scripts |
| scikit-survival | Right-censored survival workflows | references, scripts | scikit-survival | A/tool/copy+scripts |
| scvelo | RNA velocity analysis with scVelo | references, scripts | scVelo | A/tool/copy+scripts |
| scvi-tools | Probabilistic models for single-cell omics | references | scvi-tools | A/tool/copy |
| seaborn | Statistical visualizations with Seaborn | references | Seaborn, pandas | A/tool/copy |
| shap | Explain and audit predictions with SHAP | references, scripts | SHAP | A/tool/copy+scripts |
| simpy | Discrete-event simulations with SimPy | references, scripts | SimPy | A/tool/copy+scripts |
| stable-baselines3 | Reinforcement learning with Stable Baselines3 | references, scripts | Stable Baselines3, Gymnasium | A/tool/copy+scripts |
| statistical-analysis | Guided statistical analysis and APA reporting | references, scripts | — | C/none/copy+scripts |
| statistical-power | Sample sizes and power analysis | references, scripts | — | C/none/copy+scripts |
| statsmodels | Statistical models with statsmodels | references | statsmodels | A/tool/copy |
| sympy | Exact symbolic mathematics with SymPy | references | SymPy | A/tool/copy |
| tamarind | Open-source molecular tools on Tamarind Bio | references | Tamarind Bio platform | A/cloud/copy |
| tellurium | Biochemical kinetic models with Tellurium | assets, references, scripts | Tellurium, libRoadRunner | A/tool/copy+scripts |
| tiledbvcf | Genomic variant calls with TileDB-VCF | references | TileDB-VCF | A/tool/copy |
| timesfm-forecasting | Zero-shot forecasting with Google TimesFM | examples, references, scripts | Google TimesFM | A/cloud/copy+scripts |
| torch-geometric | Graph neural networks with PyTorch Geometric | references | PyTorch Geometric | A/tool/copy |
| torchdrug | Molecular graphs with TorchDrug 0.2.1 | references | TorchDrug 0.2.1 | A/tool/copy |
| transformers | Hugging Face Transformers | references | Hugging Face Transformers | A/tool/copy |
| treatment-plans | Format and validate local treatment-plan documentation | assets, references, scripts | local files | C/none/copy+scripts |
| umap-learn | Nonlinear dimensionality reduction with UMAP | references | umap-learn | A/tool/copy |
| uncertainty-and-units | Physical units and uncertainty with pint | references, scripts | pint, uncertainties | A/tool/copy+scripts |
| usfiscaldata | U.S. Treasury Fiscal Data REST API | references | US Treasury Fiscal Data API (no key) | A/api/copy |
| vaex | Large tabular datasets with Vaex | references | Vaex | A/tool/copy |
| venue-templates | Venue-specific manuscript and poster templates | assets, references, scripts | — | C/none/copy+scripts |
| waypoint-bio | Microbiome foundation models from Outpost Bio | references, scripts | Waypoint checkpoints | A/cloud/copy+scripts |
| what-if-oracle | Structured what-if scenario analysis | references | — | C/none/copy |
| zarr-python | Chunked N-D scientific arrays with Zarr-Python 3 | references | Zarr-Python 3; S3/GCS | A/tool/copy |

## The installation architecture (V2-B2)

The decision is one profile-owned skill directory, `XELOXY_HOME/skills`, as
the single source of truth. Everything else is a view of it.

The reasons are in the code already. `CapabilityHub::list_skills` reads
`XeloxyPaths::skills_dir()`, which is `XELOXY_HOME/skills`, and accepts any
subdirectory with a `SKILL.md`. That is the only place the interface reads.
The OpenCode sidecar is given its own home under the profile and looks for
skills at `~/.agents/skills` relative to that home, which is a different
folder. Rig has no skill loading at all. Three independent folders would drift
apart, so one folder is chosen and the engines are adapted to it.

The architecture has four parts:

1. **The source of truth.** `XELOXY_HOME/skills/<name>/SKILL.md` plus its
   supporting folders. The interface reads this directly. A user can add a
   folder here and it appears on the next load.
2. **The bundled set.** A curated, licence-cleared subset of the inventory
   above is embedded in the release and written into `XELOXY_HOME/skills` on
   first run and on upgrade, without overwriting a skill the user changed.
   This is what makes skills available immediately after install. Which ones
   are in the set is decided in V2-B3 from the class codes and the licence
   audit, not from convenience.
3. **The engine adapters.** On startup XELOXY syncs the source directory into
   the sidecar's `~/.agents/skills` under its profile home, so OpenCode sees
   the same skills the interface lists. Rig has no native loader, so XELOXY
   injects the selected skill's instructions into the prompt it sends; the
   skill is still one file in one place.
4. **Migration.** V2-C imports external skills into the same source directory
   through source adapters, with provenance recorded beside each imported
   skill. Migration never writes into an engine's private folder.

What this rules out: bundling a runtime, copying credentials, and installing
a skill by executing its scripts. A skill that needs an external tool is
installed as instructions and references only; the tool is a separate
dependency that the licence and security gates decide on. No skill is
executed during installation or scanning.

The consequences for the remaining items: V2-B3 copies the cleared subset
into the embedded bundle and writes the sync; V2-B4 writes a reason for every
skill left out; V2-B5 and V2-B6 build the runtime and the list/grid views over
the one source directory; V2-C writes adapters that all land in it.

## What is bundled (V2-B3)

Two skills are embedded in the release and written into
`XELOXY_HOME/skills` on first run: `karpathy-guidelines` and
`fixing-metadata`. Both are MIT with attribution in the file, both are pure
instructions with no supporting folders, and neither needs a tool, runtime,
account or network service. `bundled_skills::install` writes a skill only when
its `SKILL.md` is missing, so a skill the person has changed is never
overwritten. A live run confirmed both appear in `GET /api/skills` after a
fresh start.

This is deliberately a small first set. The rest of the inventory is not
bundled yet because the licence audit (V2-F4) has not cleared it and because
most of it needs an external dependency. The mechanism is in place, so adding
a cleared skill later is a matter of adding one entry to the embedded list.

## Why the rest are not bundled (V2-B4)

Every skill in the tables above is accounted for by one of these reasons. The
class code and dependency column on each row say which one applies.

| Reason | Skills | What would be needed |
| --- | --- | --- |
| Already bundled | 2 | Nothing; they ship now |
| Licence not cleared | 13 | A rights decision for GPL-2.0, GPLv3, GPL-3.0-or-later, CC BY-NC-SA 4.0, "Unknown" and "Complete terms in LICENSE.txt" entries |
| No licence declared | 133 | The author's licence confirmed, or the skill left out |
| Other permissive licence | 49 | The BSD/Apache notice carried into the third-party notices (V2-F5) |
| MIT but needs a runtime, API or account | 139 | The external tool or service available, or the skill left as instructions only |
| Duplicate name | 1 | `humanizer` is in both AGENTS and OPENCODE; one copy is enough |

The counts are from the real frontmatter: 141 MIT, 49 other permissive, 13
restrictive and 133 with no licence field, of which two MIT skills are the
bundled ones. The 139 figure is the MIT remainder that carries a dependency
in the inventory; those are not refused, they are simply not useful without
their tool. None of them is silently dropped: all 336 remain listed above
with their name, source, description, supporting folders and dependency.

No skill is executed during installation or scanning, and no credential or
API key is copied into the bundle.

## What this means for the next items

- **V2-B2** must choose one installation architecture for three very
  different sets: pure instruction skills, skills with scripts, and skills
  that need an external runtime. The class codes above are the input.
- **V2-B3** bundles only what the licence audit (V2-F4) clears. The `humanizer`
  duplicate is counted once. The `U` class is empty today: nothing is marked
  unsupported outright, but the `A/cloud` and `A/browser` skills need a
  runtime or an account that a clean install will not have.
- **V2-B4** must write a reason for each skill that is not bundled. The
  dependency column is the starting point for those reasons.
- No credential, API key or token was copied into this inventory. Only names,
  descriptions, folder names and dependency names are recorded.
