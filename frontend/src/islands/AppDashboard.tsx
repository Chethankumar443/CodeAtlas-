'use client';
import { useState, useEffect, useCallback, useRef } from 'react';
import type { OrbState } from 'thinking-orbs';
import { createCloudlet, type ReactCloudletController } from '@cloudlet/toast';
import { Topbar } from '../components/layout/Topbar';
import { type SidebarBackgroundJob } from '../components/layout/Sidebar';
import { FloatingNav } from '../components/layout/FloatingNav';
import { Toaster } from '@/components/ui/toaster';
import { Onboarding, type OnboardingStep } from '@/components/ui/onboarding/onboarding';
import {
  AnalyzePane,
  type AnalysisMode,
  type TokenBudget,
  type AnalysisLogEntry,
} from '../components/sections/Hero';
import { RepoInsights } from '../components/sections/RepoInsights';
import { ChatCopilot } from '../components/sections/ChatCopilot';
import { HistoryTimeline } from '../components/sections/HistoryTimeline';
import { SettingsPage } from '../components/sections/SettingsPage';
import { ApiService, isTauriRuntime } from '../lib/api';
import type { RepositoryAnalysis, SessionHistoryItem } from '../types';

type ActiveTab = 'analyze' | 'insights' | 'chat' | 'history' | 'settings';

export const ANALYSIS_PHASES: { label: string; state: OrbState }[] = [
  { label: 'Ingesting repository source…', state: 'searching' },
  { label: 'Scanning files and redacting secrets locally…', state: 'solving' },
  { label: 'Synthesizing architecture blueprint…', state: 'weaving' },
];

const ONBOARDING_STEPS: OnboardingStep[] = [
  {
    id: 'analyze-nav',
    target: '[data-tour="nav-analyze"]',
    title: 'Welcome to GRIS',
    body: 'Start here to reverse-engineer any public GitHub repo or local folder on your PC. Scans run in the background even if you switch tabs.',
  },
  {
    id: 'local-folder',
    target: '[data-tour="local-folder-btn"]',
    title: '100% Free Local Folder Scans',
    body: 'Pick any folder (or press Ctrl+O / drag-and-drop it onto GRIS). Rust walks it offline, respects .gitignore, and scrubs 15 secret patterns locally.',
  },
  {
    id: 'composer-controls',
    target: '[data-tour="analyze-composer"]',
    title: 'Offline Audit, AI Blueprint & Token Budget',
    body: 'Switch between zero-cost Offline Audit and AI Blueprint, and cap context at 8k / 32k / 128k tokens so free-tier models never overflow.',
  },
  {
    id: 'copilot-nav',
    target: '[data-tour="nav-copilot"]',
    title: 'Streaming Codebase Copilot',
    body: 'Ask architectural questions grounded in any indexed repository from History—with live token streaming and an instant Stop control.',
  },
  {
    id: 'settings-nav',
    target: '[data-tour="nav-settings"]',
    title: 'Bring Any Free or Local Key',
    body: 'Paste an OpenRouter, Groq, Gemini, or OpenAI key to auto-detect the provider and filter Free models, or run completely offline with Ollama.',
  },
];

function nowStamp(): string {
  return new Date().toTimeString().slice(0, 8);
}

export default function AppDashboard() {
  const [activeTab, setActiveTab] = useState<ActiveTab>('analyze');
  const activeTabRef = useRef<ActiveTab>('analyze');
  const [theme, setTheme] = useState<'light' | 'dark'>('dark');
  const [hasApiKey, setHasApiKey] = useState<boolean>(true);
  const [providerPreset, setProviderPreset] = useState<string>('OpenAI');

  // First-launch-only onboarding tour (never shown for existing users with sessions)
  const [tourOpen, setTourOpen] = useState(false);
  const tourCheckedRef = useRef(false);
  const themeInitializedRef = useRef(false);

  // Lifted persistent analysis job state (survives tab switches)
  const [composerText, setComposerText] = useState('');
  const [mode, setMode] = useState<AnalysisMode>('blueprint');
  const [tokenBudget, setTokenBudget] = useState<TokenBudget>(32000);
  const [analysisRunning, setAnalysisRunning] = useState(false);
  const [analysisPhaseIdx, setAnalysisPhaseIdx] = useState(0);
  const [analysisStartedAt, setAnalysisStartedAt] = useState<number | undefined>();
  const [analysisTargetLabel, setAnalysisTargetLabel] = useState('');
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [analysisLogs, setAnalysisLogs] = useState<AnalysisLogEntry[]>([]);
  const [hasUnreadResult, setHasUnreadResult] = useState(false);

  const [currentAnalysis, setCurrentAnalysis] = useState<RepositoryAnalysis | null>(null);
  const [chatPrompt, setChatPrompt] = useState('');
  const [chatSessionId, setChatSessionId] = useState<number | undefined>();
  const [chatRepoName, setChatRepoName] = useState<string>('');
  const [toastController, setToastController] = useState<ReactCloudletController | null>(null);
  const toastControllerRef = useRef<ReactCloudletController | null>(null);

  useEffect(() => {
    const ctrl = createCloudlet();
    toastControllerRef.current = ctrl;
    setToastController(ctrl);
    return () => {
      toastControllerRef.current = null;
      ctrl.dispose();
    };
  }, []);

  useEffect(() => {
    activeTabRef.current = activeTab;
    if (activeTab === 'insights') {
      setHasUnreadResult(false);
    }
  }, [activeTab]);

  useEffect(() => {
    const root = document.documentElement;
    root.setAttribute('data-theme', theme);
    root.classList.toggle('dark', theme === 'dark');
  }, [theme]);

  useEffect(() => {
    if (!analysisRunning) {
      setAnalysisPhaseIdx(0);
      return;
    }
    const t1 = setTimeout(() => setAnalysisPhaseIdx(1), 1400);
    const t2 = setTimeout(() => setAnalysisPhaseIdx(2), 3200);
    return () => {
      clearTimeout(t1);
      clearTimeout(t2);
    };
  }, [analysisRunning]);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => {
      const next = prev === 'light' ? 'dark' : 'light';
      ApiService.saveConfig({ theme: next }).catch(() => {});
      return next;
    });
  }, []);

  const addToast = useCallback((message: string, type: 'success' | 'error' | 'info' = 'info') => {
    toastControllerRef.current?.show({
      title: message,
      kind: type,
    });
  }, []);

  const appendLog = useCallback((text: string, level: AnalysisLogEntry['level'] = 'info') => {
    setAnalysisLogs((prev) => [...prev, { time: nowStamp(), level, text }]);
  }, []);

  const runAnalysis = useCallback(
    async (rawUrl: string, overrideMode?: AnalysisMode) => {
      if (analysisRunning) {
        addToast('An analysis is already running in the background.', 'info');
        return;
      }

      const trimmed = rawUrl.trim().replace(/^["']|["']$/g, '');
      const selectedMode = overrideMode ?? mode;
      setAnalysisError(null);

      const check = ApiService.validateRepoUrl(trimmed);
      if (!check.valid) {
        setAnalysisError(check.error || 'Enter a valid GitHub URL or local folder path.');
        return;
      }

      const label = `${check.owner}/${check.repo}`;
      setComposerText(trimmed);
      setAnalysisTargetLabel(label);
      setAnalysisRunning(true);
      setAnalysisPhaseIdx(0);
      setAnalysisStartedAt(Date.now());
      setAnalysisLogs([]);
      setHasUnreadResult(false);

      addToast(`Started background analysis for ${label}`, 'info');
      appendLog(
        `target ${label} (${check.isLocal ? 'local · .gitignore-aware' : `mode=${selectedMode}`} · budget=${Math.round(tokenBudget / 1000)}k tok)`,
        'info',
      );
      appendLog(
        check.isLocal
          ? 'walking local directory, parsing dependencies, and redacting secrets offline in Rust'
          : isTauriRuntime()
            ? 'dispatching archive fetch, dependency audit, and local secret scan to Rust engine'
            : 'starting repository analysis pipeline',
        'info',
      );

      try {
        const result: any = await ApiService.startAnalysis(trimmed, selectedMode, tokenBudget);
        appendLog(
          `indexed ${result.fileCount ?? result.totalFiles ?? 0} files · ${result.primaryLanguage || 'Unknown'} · ~${(result.estimatedTokens ?? 0).toLocaleString()} tok`,
          'ok',
        );
        appendLog('blueprint stored in local SQLite index', 'ok');

        const rawName = result.name || result.repoName || check.repo || '';
        const cleanName = rawName.includes('/') ? rawName.split('/').pop() || rawName : rawName;

        const normalized: RepositoryAnalysis = {
          id: String(result.id ?? result.sessionId ?? Date.now()),
          url: trimmed,
          owner: result.owner || check.owner || '',
          name: cleanName,
          branch: result.branch || (check.isLocal ? 'local' : 'main'),
          description: result.description || '',
          starsCount: result.starsCount ?? result.stars ?? 0,
          forksCount: result.forksCount ?? result.forks ?? 0,
          primaryLanguage: result.primaryLanguage || 'Unknown',
          languages: Array.isArray(result.languages) ? result.languages : [],
          fileCount: result.fileCount ?? result.totalFiles ?? 0,
          totalLinesOfCode: result.totalLinesOfCode ?? 0,
          sizeFormatted: result.sizeFormatted || 'N/A',
          license:
            result.license && typeof result.license === 'object'
              ? result.license
              : {
                  spdxId: typeof result.license === 'string' ? result.license : 'unknown',
                  name: typeof result.license === 'string' ? result.license : 'Unknown',
                  isCopyleft: false,
                  requiresAttribution: true,
                },
          dependenciesCount: Array.isArray(result.dependencies) ? result.dependencies.length : 0,
          astModulesCount: result.astModulesCount ?? 0,
          sessionId: Number(result.id ?? result.sessionId) || undefined,
          ...(result.recreationPrompt ? { recreationPrompt: result.recreationPrompt } : {}),
          ...(result.redactions ? { redactions: result.redactions } : {}),
          ...(result.dependencies ? { dependencies: result.dependencies } : {}),
          ...(typeof result.estimatedTokens === 'number' ? { estimatedTokens: result.estimatedTokens } : {}),
          ...(typeof result.secretWarnings === 'number' ? { secretWarnings: result.secretWarnings } : {}),
        } as RepositoryAnalysis;

        setCurrentAnalysis(normalized);
        if (normalized.sessionId) {
          setChatSessionId(normalized.sessionId);
          setChatRepoName(
            normalized.owner ? `${normalized.owner}/${normalized.name}` : normalized.name,
          );
        }

        if (activeTabRef.current === 'analyze') {
          setActiveTab('insights');
        } else {
          setHasUnreadResult(true);
        }
        addToast(`Analysis complete: ${normalized.owner}/${normalized.name}`, 'success');
      } catch (err: any) {
        const msg = typeof err === 'string' ? err : err?.message || 'Repository analysis failed.';
        setAnalysisError(msg);
        appendLog(msg, 'err');
        addToast(msg, 'error');
      } finally {
        setAnalysisRunning(false);
      }
    },
    [addToast, analysisRunning, appendLog, mode, tokenBudget],
  );

  const refreshConfig = useCallback(() => {
    ApiService.getConfig()
      .then((config: any) => {
        if (!themeInitializedRef.current) {
          themeInitializedRef.current = true;
          if (config.theme === 'light' || config.theme === 'dark') {
            setTheme(config.theme);
          }
        }
        setHasApiKey(Boolean(config.has_api_key));
        if (config.provider_preset) {
          setProviderPreset(config.provider_preset);
        }

        // Strict first-launch-only onboarding check: ONLY for brand-new installs with 0 saved sessions
        if (!tourCheckedRef.current) {
          tourCheckedRef.current = true;
          if (!config.first_run_complete) {
            ApiService.getHistory()
              .then((sessions) => {
                if (!sessions || sessions.length === 0) {
                  setTimeout(() => setTourOpen(true), 450);
                } else {
                  // Existing user with history — mark complete silently and never interrupt
                  ApiService.saveConfig({ first_run_complete: true }).catch(() => {});
                }
              })
              .catch(() => {});
          }
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshConfig();
  }, [refreshConfig, activeTab]);

  // Global native OS folder drop listener
  useEffect(() => {
    const onFolderDropped = (e: Event) => {
      const folderPath = (e as CustomEvent<string>).detail;
      if (folderPath) {
        setActiveTab('analyze');
        runAnalysis(folderPath);
      }
    };
    window.addEventListener('codeatlas:folder-dropped', onFolderDropped);
    return () => window.removeEventListener('codeatlas:folder-dropped', onFolderDropped);
  }, [runAnalysis]);

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      const isMod = e.ctrlKey || e.metaKey;
      if (isMod && e.key === ',') {
        e.preventDefault();
        setActiveTab('settings');
      } else if (isMod && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        ApiService.pickLocalFolder()
          .then((folder) => {
            if (folder) {
              setActiveTab('analyze');
              runAnalysis(folder);
            }
          })
          .catch(() => {});
      } else if (isMod && e.key === '1') {
        e.preventDefault();
        setActiveTab('analyze');
      } else if (isMod && e.key === '2') {
        e.preventDefault();
        setActiveTab('insights');
      } else if (isMod && e.key === '3') {
        e.preventDefault();
        setActiveTab('chat');
      } else if (isMod && e.key === '4') {
        e.preventDefault();
        setActiveTab('history');
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [runAnalysis]);

  const handleOpenChatWithPrompt = (prompt: string) => {
    setChatPrompt(prompt);
    setActiveTab('chat');
    addToast('Prompt loaded into Copilot', 'info');
  };

  const handleHistorySelect = (item: SessionHistoryItem) => {
    const loadedAnalysis: RepositoryAnalysis = {
      id: item.id,
      url: item.repoUrl,
      owner: item.owner,
      name: item.repoName,
      branch: 'main',
      description: '',
      starsCount: 0,
      forksCount: 0,
      primaryLanguage: item.language,
      languages: [{ name: item.language, percentage: 100, color: '#71717a' }],
      fileCount: item.fileCount,
      totalLinesOfCode: 0,
      sizeFormatted: 'N/A',
      license: {
        spdxId: item.licenseSpdx || 'unknown',
        name: item.licenseSpdx || 'Unknown',
        isCopyleft: false,
        requiresAttribution: true,
      },
      dependenciesCount: 0,
      astModulesCount: 0,
      sessionId: item.sessionId ?? Number(item.id),
    };
    setCurrentAnalysis(loadedAnalysis);
    const sid = item.sessionId ?? Number(item.id);
    if (sid) {
      setChatSessionId(sid);
      setChatRepoName(item.repoName || item.repoUrl);
    }
    setActiveTab('insights');
    addToast(`Loaded ${item.repoName || item.repoUrl}`, 'info');
  };

  const activePhase = ANALYSIS_PHASES[analysisPhaseIdx] || ANALYSIS_PHASES[0];
  const backgroundJob: SidebarBackgroundJob = {
    running: analysisRunning,
    targetLabel: analysisTargetLabel,
    phaseIndex: analysisPhaseIdx,
    totalPhases: ANALYSIS_PHASES.length,
    phaseLabel: activePhase.label.replace('…', ''),
    orbState: activePhase.state,
    hasUnreadResult,
  };

  return (
    <div className="flex h-[100dvh] flex-col overflow-hidden bg-background text-foreground">
      <Topbar
        activeTab={activeTab}
        repoName={
          currentAnalysis
            ? currentAnalysis.name.includes('/')
              ? currentAnalysis.name
              : currentAnalysis.owner
                ? `${currentAnalysis.owner}/${currentAnalysis.name}`
                : currentAnalysis.name
            : undefined
        }
        theme={theme}
        onToggleTheme={toggleTheme}
        onOpenSettings={() => setActiveTab('settings')}
        onOpenInsights={() => setActiveTab('insights')}
      />

      <FloatingNav
        activeTab={activeTab}
        setActiveTab={(tab) => setActiveTab(tab as ActiveTab)}
        backgroundJob={backgroundJob}
      />

      <main className="flex flex-1 flex-col overflow-hidden bg-background">
        {activeTab === 'analyze' && (
          <AnalyzePane
            hasApiKey={hasApiKey}
            providerPreset={providerPreset}
            composerText={composerText}
            onComposerTextChange={(next) => {
              setComposerText(next);
              if (analysisError) setAnalysisError(null);
            }}
            mode={mode}
            onModeChange={setMode}
            tokenBudget={tokenBudget}
            onTokenBudgetChange={setTokenBudget}
            running={analysisRunning}
            phaseIdx={analysisPhaseIdx}
            startedAt={analysisStartedAt}
            error={analysisError}
            logs={analysisLogs}
            onRunAnalysis={(target) => runAnalysis(target)}
            onOpenSettings={() => setActiveTab('settings')}
          />
        )}
        {activeTab === 'insights' && (
          <RepoInsights
            analysis={currentAnalysis}
            onOpenChatWithPrompt={handleOpenChatWithPrompt}
          />
        )}
        {activeTab === 'chat' && (
          <ChatCopilot
            initialPromptText={chatPrompt}
            sessionId={chatSessionId}
            activeRepoName={chatRepoName}
            onSelectSession={(sid, name) => {
              setChatSessionId(sid);
              setChatRepoName(name);
            }}
            onDropOrPickFolder={(folder) => {
              setActiveTab('analyze');
              runAnalysis(folder);
            }}
          />
        )}
        {activeTab === 'history' && (
          <HistoryTimeline onSelectHistoryItem={handleHistorySelect} />
        )}
        {activeTab === 'settings' && (
          <SettingsPage
            theme={theme}
            onToggleTheme={toggleTheme}
            onReplayTour={() => {
              setActiveTab('analyze');
              setTimeout(() => setTourOpen(true), 200);
            }}
          />
        )}
      </main>

      <Onboarding
        steps={ONBOARDING_STEPS}
        open={tourOpen}
        onOpenChange={setTourOpen}
        onFinish={() => {
          setTourOpen(false);
          ApiService.saveConfig({ first_run_complete: true }).catch(() => {});
        }}
      />

      <Toaster controller={toastController} position="top-center" theme={theme} />
    </div>
  );
}
