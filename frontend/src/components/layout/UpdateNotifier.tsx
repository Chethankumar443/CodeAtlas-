'use client';
import React, { useEffect, useState } from 'react';
import {
  DownloadIcon,
  CheckCircleIcon,
  LinkExternalIcon,
  ShieldCheckIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Separator } from '@/components/ui/separator';
import { Spinner } from '@/components/ui/spinner';
import {
  Dialog,
  DialogPopup,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import { ApiService, type UpdateInfo } from '@/lib/api';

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
        <DialogPopup className="max-w-md p-6">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2 text-[15px]">
              <DownloadIcon size={16} className="text-emerald-500" />
              <span>CodeAtlas Update Available</span>
            </DialogTitle>
            <DialogDescription className="text-[12.5px]">
              A new GitHub Release is ready to install.
            </DialogDescription>
          </DialogHeader>

          <div className="mt-4 flex items-center gap-2 font-mono text-[11.5px]">
            <Badge variant="outline">v{info.current_version}</Badge>
            <span className="text-muted-foreground">→</span>
            <Badge variant="success">v{info.latest_version}</Badge>
            {info.asset_name && (
              <span className="ml-auto truncate text-[10.5px] text-muted-foreground max-w-[190px]">
                {info.asset_name}
              </span>
            )}
          </div>

          <Separator className="my-4" />

          <Alert variant="info" className="py-2.5">
            <ShieldCheckIcon size={14} />
            <AlertDescription className="text-[12px]">
              Your SQLite history, indexed repositories, chat threads, and OS Keyring API keys stay completely untouched.
            </AlertDescription>
          </Alert>

          {info.release_notes && (
            <div className="mt-3 max-h-36 overflow-y-auto rounded-lg border border-border bg-muted/40 p-3 font-mono text-[11px] leading-relaxed text-muted-foreground whitespace-pre-wrap">
              {info.release_notes.trim()}
            </div>
          )}

          {installMessage && (
            <Alert variant="success" className="mt-3 py-2.5">
              <CheckCircleIcon size={14} />
              <AlertDescription className="text-[12px]">{installMessage}</AlertDescription>
            </Alert>
          )}

          {error && (
            <Alert variant="error" className="mt-3 py-2.5">
              <AlertDescription className="text-[12px]">{error}</AlertDescription>
            </Alert>
          )}

          <DialogFooter className="mt-5 flex items-center justify-between gap-2 sm:justify-between">
            <Button
              type="button"
              variant="ghost"
              size="xs"
              onClick={() => window.open(info.release_url, '_blank', 'noopener,noreferrer')}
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
          </DialogFooter>
        </DialogPopup>
      </Dialog>
    </>
  );
};
