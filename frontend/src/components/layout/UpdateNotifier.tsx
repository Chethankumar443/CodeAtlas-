'use client';
import React, { useEffect, useState } from 'react';
import {
  DownloadIcon,
  CheckCircleIcon,
  LinkExternalIcon,
  ShieldCheckIcon,
  ArrowRightIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Spinner } from '@/components/ui/spinner';
import {
  Dialog,
  DialogPopup,
  DialogTitle,
  DialogDescription,
} from '@/components/ui/dialog';
import {
  Frame,
  FramePanel,
  FrameHeader,
  FrameFooter,
} from '@/components/ui/frame';
import { ApiService, type UpdateInfo } from '@/lib/api';

function formatReleaseNotes(raw: string): string {
  return raw
    .replace(/\*\*(.*?)\*\*/g, '$1')
    .replace(/__(.*?)__/g, '$1')
    .replace(/^#+\s*/gm, '')
    .trim();
}

export const UpdateNotifier: React.FC = () => {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [open, setOpen] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installMessage, setInstallMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    ApiService.checkForUpdate()
      .then((res) => {
        if (active && res?.update_available) {
          setInfo(res);
        }
      })
      .catch(() => {
        // Offline or rate-limited — stay silent
      });
    return () => {
      active = false;
    };
  }, []);

  if (!info || !info.update_available) return null;

  const handleInstall = async () => {
    if (!info.asset_download_url || !info.asset_name) {
      window.open(info.release_url, '_blank', 'noopener,noreferrer');
      return;
    }
    setInstalling(true);
    setError(null);
    setInstallMessage(null);
    try {
      const message = await ApiService.installUpdate(
        info.asset_download_url,
        info.asset_name,
      );
      setInstallMessage(message);
    } catch (err: unknown) {
      const msg =
        typeof err === 'string'
          ? err
          : err && typeof err === 'object' && 'message' in err
            ? String((err as { message: unknown }).message)
            : 'Could not download the update. You can download it manually from GitHub Releases.';
      setError(msg);
    } finally {
      setInstalling(false);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="xs"
        onClick={() => setOpen(true)}
        className="h-6.5 gap-1.5 rounded-full border-emerald-500/40 bg-emerald-500/10 px-2.5 font-mono text-[10.5px] text-emerald-700 hover:bg-emerald-500/15 dark:text-emerald-300"
        aria-label={`Update available: v${info.latest_version}`}
      >
        <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500 animate-pulse" />
        <span>Update v{info.latest_version}</span>
      </Button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogPopup className="max-w-[460px] overflow-hidden border-0 bg-transparent p-0 shadow-none">
          <Frame className="shadow-2xl backdrop-blur-xl">
            <FrameHeader className="pr-10">
              <DialogTitle className="flex items-center gap-2 text-[15px] font-semibold tracking-tight text-foreground">
                <span className="flex h-6 w-6 items-center justify-center rounded-md border border-border bg-background text-emerald-500">
                  <DownloadIcon size={13} />
                </span>
                <span>CodeAtlas Update Available</span>
              </DialogTitle>
              <DialogDescription className="text-[12px] text-muted-foreground">
                A new GitHub Release is ready to install.
              </DialogDescription>
            </FrameHeader>

            <FramePanel className="flex flex-col gap-3 p-3.5">
              {/* Version transition row */}
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-mono text-[11px]">
                  <Badge variant="outline" className="px-2 py-0.5 font-mono text-[10.5px]">
                    v{info.current_version}
                  </Badge>
                  <ArrowRightIcon size={12} className="text-muted-foreground" />
                  <Badge variant="success" className="px-2 py-0.5 font-mono text-[10.5px]">
                    v{info.latest_version}
                  </Badge>
                </div>
                {info.asset_name && (
                  <span className="max-w-[200px] truncate rounded-md border border-border/70 bg-muted/50 px-2 py-0.5 font-mono text-[10px] text-muted-foreground">
                    {info.asset_name}
                  </span>
                )}
              </div>

              {/* Data preservation guarantee */}
              <div className="flex items-start gap-2.5 rounded-lg border border-border/70 bg-muted/35 px-3 py-2.5">
                <ShieldCheckIcon size={14} className="mt-0.5 shrink-0 text-emerald-500" />
                <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                  Your SQLite history, indexed repositories, chat threads, and OS Keyring API keys stay completely untouched.
                </p>
              </div>

              {/* Formatted release notes — wraps cleanly with zero horizontal scroll */}
              {info.release_notes && (
                <div className="max-h-36 overflow-y-auto overflow-x-hidden rounded-lg border border-border/70 bg-background/70 px-3 py-2.5 font-mono text-[11px] leading-relaxed text-muted-foreground whitespace-pre-wrap break-all">
                  {formatReleaseNotes(info.release_notes)}
                </div>
              )}

              {installMessage && (
                <div className="flex items-start gap-2 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-[11.5px] text-emerald-700 dark:text-emerald-300">
                  <CheckCircleIcon size={14} className="mt-0.5 shrink-0" />
                  <span className="break-words">{installMessage}</span>
                </div>
              )}

              {error && (
                <div className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-[11.5px] text-destructive break-words">
                  {error}
                </div>
              )}
            </FramePanel>

            <FrameFooter>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => window.open(info.release_url, '_blank', 'noopener,noreferrer')}
                className="text-muted-foreground hover:text-foreground"
              >
                <LinkExternalIcon size={12} />
                <span>View release</span>
              </Button>
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => setOpen(false)}
                  disabled={installing}
                >
                  Later
                </Button>
                <Button
                  type="button"
                  size="sm"
                  onClick={handleInstall}
                  disabled={installing}
                >
                  {installing ? (
                    <>
                      <Spinner className="h-3.5 w-3.5" />
                      <span>Downloading…</span>
                    </>
                  ) : (
                    <>
                      <DownloadIcon size={13} />
                      <span>{info.asset_download_url ? 'Download & Install' : 'Open Release'}</span>
                    </>
                  )}
                </Button>
              </div>
            </FrameFooter>
          </Frame>
        </DialogPopup>
      </Dialog>
    </>
  );
};
