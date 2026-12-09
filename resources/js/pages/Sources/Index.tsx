import { router } from '@inertiajs/react';

import StatePanel from '../../components/StatePanel';
import AppLayout from '../../layouts/AppLayout';
import type { ProviderHealth, RemoteExtension, SourceItem } from '../../types/manga';

interface Props {
    health: ProviderHealth;
    providerError: string | null;
    extensions: RemoteExtension[];
    sources: SourceItem[];
}

export default function SourcesIndex({ health, providerError, extensions, sources }: Props) {
    function toggleSource(source: SourceItem) {
        router.patch(`/sources/${source.id}`, { is_enabled: !source.isEnabled }, { preserveScroll: true });
    }

    return (
        <AppLayout title="Fontes e provedor">
            <div className="flex flex-col gap-6">
                <section className="rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div>
                            <h1 className="text-lg font-semibold text-white">Fontes e extensões</h1>
                            <p className="text-xs text-zinc-400">
                                Provedor ativo: <span className="font-medium text-zinc-200">{health.provider}</span>
                                {health.version && (
                                    <>
                                        {' '}
                                        · {health.version}
                                        {health.build_type ? ` (${health.build_type})` : ''}
                                    </>
                                )}
                            </p>
                        </div>

                        <div className="flex items-center gap-2">
                            <span
                                className={
                                    health.reachable
                                        ? 'inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/15 px-3 py-1 text-xs font-medium text-emerald-300'
                                        : 'inline-flex items-center gap-1.5 rounded-full border border-rose-500/30 bg-rose-500/15 px-3 py-1 text-xs font-medium text-rose-200'
                                }
                            >
                                <span
                                    className={`size-2 rounded-full ${health.reachable ? 'bg-emerald-400' : 'bg-rose-400'}`}
                                />
                                {health.reachable ? 'Conectado' : 'Indisponível'}
                            </span>

                            <button
                                type="button"
                                onClick={() => router.reload()}
                                className="rounded-lg border border-zinc-700 bg-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-700"
                            >
                                Atualizar
                            </button>
                        </div>
                    </div>

                    {providerError && (
                        <p role="alert" className="mt-3 text-xs text-rose-300">
                            {providerError}
                        </p>
                    )}
                </section>

                <section aria-labelledby="sources-list-heading" className="flex flex-col gap-3">
                    <div className="flex items-baseline justify-between gap-2">
                        <h2 id="sources-list-heading" className="text-base font-semibold text-white">
                            Fontes disponíveis ({sources.length})
                        </h2>
                        <span className="text-xs text-zinc-400">Ative ou desative fontes usadas na busca global</span>
                    </div>

                    {sources.length === 0 ? (
                        <StatePanel
                            title="Nenhuma fonte disponível"
                            description="Instale extensões no Suwayomi Server (porta 4567) e clique em Atualizar."
                        />
                    ) : (
                        <ul className="divide-y divide-zinc-800/80 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-900/60">
                            {sources.map((source) => (
                                <li key={source.id} className="flex items-center justify-between gap-3 px-4 py-3">
                                    <div className="min-w-0">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="truncate text-sm font-medium text-zinc-100">
                                                {source.name}
                                            </span>
                                            <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] text-zinc-300">
                                                {source.lang}
                                            </span>
                                            {source.isNsfw && (
                                                <span className="rounded bg-rose-500/20 px-1.5 py-0.5 text-[10px] font-medium text-rose-300">
                                                    NSFW
                                                </span>
                                            )}
                                            {source.supportsLatest && (
                                                <span className="rounded bg-zinc-800/80 px-1.5 py-0.5 text-[10px] text-zinc-400">
                                                    Recentes
                                                </span>
                                            )}
                                        </div>
                                        <p className="mt-0.5 text-[11px] text-zinc-500">ID: {source.externalId}</p>
                                    </div>

                                    <button
                                        type="button"
                                        role="switch"
                                        aria-checked={source.isEnabled}
                                        onClick={() => toggleSource(source)}
                                        className={
                                            source.isEnabled
                                                ? 'shrink-0 rounded-md border border-indigo-500/40 bg-indigo-500/20 px-3 py-1 text-xs font-medium text-indigo-200 hover:bg-indigo-500/30'
                                                : 'shrink-0 rounded-md border border-zinc-700 bg-zinc-800 px-3 py-1 text-xs font-medium text-zinc-400 hover:text-zinc-200'
                                        }
                                    >
                                        {source.isEnabled ? 'Ativa' : 'Inativa'}
                                    </button>
                                </li>
                            ))}
                        </ul>
                    )}
                </section>

                <section aria-labelledby="extensions-list-heading" className="flex flex-col gap-3">
                    <h2 id="extensions-list-heading" className="text-base font-semibold text-white">
                        Extensões instaladas ({extensions.length})
                    </h2>

                    {extensions.length === 0 ? (
                        <StatePanel
                            title="Nenhuma extensão instalada no Suwayomi"
                            description="Adicione um repositório de extensões na interface do Suwayomi Server e instale suas fontes preferidas."
                        />
                    ) : (
                        <ul className="divide-y divide-zinc-800/80 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-900/60">
                            {extensions.map((ext) => (
                                <li
                                    key={ext.pkg_name}
                                    className="flex flex-wrap items-center justify-between gap-2 px-4 py-3"
                                >
                                    <div className="min-w-0">
                                        <p className="truncate text-sm font-medium text-zinc-100">{ext.name}</p>
                                        <p className="truncate text-xs text-zinc-500">{ext.pkg_name}</p>
                                    </div>

                                    <div className="flex items-center gap-2 text-xs">
                                        <span className="rounded bg-zinc-800 px-2 py-0.5 text-zinc-300">
                                            {ext.lang}
                                        </span>
                                        {ext.version && <span className="text-zinc-400">v{ext.version}</span>}
                                        {ext.has_update && (
                                            <span className="rounded bg-amber-500/20 px-2 py-0.5 text-amber-300">
                                                Atualização disponível
                                            </span>
                                        )}
                                        {ext.is_obsolete && (
                                            <span className="rounded bg-rose-500/20 px-2 py-0.5 text-rose-300">
                                                Obsoleta
                                            </span>
                                        )}
                                    </div>
                                </li>
                            ))}
                        </ul>
                    )}
                </section>
            </div>
        </AppLayout>
    );
}
