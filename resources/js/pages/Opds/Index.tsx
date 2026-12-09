import { Form, usePage } from '@inertiajs/react';
import { useState } from 'react';

import AppLayout from '../../layouts/AppLayout';
import type { SharedProps } from '../../types/auth';

interface OpdsCredentialSummary {
    username: string;
    lastUsedAt: string | null;
    updatedAt: string;
}

interface OpdsPageProps extends SharedProps {
    credential: OpdsCredentialSummary | null;
    opdsUrl: string;
    requireHttps: boolean;
    suggestedUsername: string;
}

function formatDateTime(value: string | null): string {
    if (!value) {
        return 'Nunca utilizada';
    }
    const parsed = new Date(value);
    if (Number.isNaN(parsed.getTime())) {
        return value;
    }
    return parsed.toLocaleString('pt-BR', {
        dateStyle: 'short',
        timeStyle: 'short',
    });
}

export default function OpdsIndex() {
    const page = usePage<OpdsPageProps>();
    const { credential, opdsUrl, requireHttps, suggestedUsername } = page.props;
    const generatedSecret = typeof page.flash?.opdsSecret === 'string' ? page.flash.opdsSecret : null;

    const [copiedField, setCopiedField] = useState<'url' | 'secret' | null>(null);

    async function copyText(text: string, field: 'url' | 'secret') {
        try {
            await navigator.clipboard.writeText(text);
            setCopiedField(field);
            window.setTimeout(() => setCopiedField(null), 2000);
        } catch {
            // Clipboard API may be unavailable on non-HTTPS local origins.
        }
    }

    return (
        <AppLayout title="OPDS / KOReader">
            <div className="mx-auto flex max-w-3xl flex-col gap-6">
                <header>
                    <h1 className="text-xl font-semibold text-white sm:text-2xl">Catálogo OPDS (KOReader)</h1>
                    <p className="mt-1 text-sm text-zinc-400">
                        Conecte o KOReader no seu Kindle para navegar e baixar capítulos CBZ usando uma credencial
                        dedicada, independente da senha principal da sua conta.
                    </p>
                </header>

                <section className="rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-4 sm:p-5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <h2 className="text-sm font-semibold text-zinc-100">Endereço do catálogo OPDS 1.2</h2>
                        <span
                            className={
                                requireHttps
                                    ? 'rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-medium text-emerald-300'
                                    : 'rounded-full border border-amber-500/30 bg-amber-500/10 px-2.5 py-0.5 text-[11px] font-medium text-amber-300'
                            }
                        >
                            {requireHttps ? 'HTTPS obrigatório ativo' : 'Modo local (HTTPS obrigatório em produção)'}
                        </span>
                    </div>

                    <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:items-center">
                        <code className="flex-1 overflow-x-auto rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-indigo-300 sm:text-sm">
                            {opdsUrl}
                        </code>
                        <button
                            type="button"
                            onClick={() => copyText(opdsUrl, 'url')}
                            className="rounded-lg border border-zinc-700 bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-100 transition hover:bg-zinc-700"
                        >
                            {copiedField === 'url' ? 'Copiado!' : 'Copiar URL'}
                        </button>
                    </div>
                </section>

                {generatedSecret && (
                    <section role="status" className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-4 sm:p-5">
                        <h2 className="text-sm font-semibold text-amber-200">
                            Nova senha OPDS gerada (exibida apenas uma vez)
                        </h2>
                        <p className="mt-1 text-xs text-amber-100/80">
                            Anote ou copie esta senha para configurar no KOReader. Depois de sair desta tela, apenas o
                            hash seguro ficará armazenado no banco de dados.
                        </p>
                        <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:items-center">
                            <code className="flex-1 overflow-x-auto rounded-lg border border-amber-500/40 bg-zinc-950 px-3 py-2 font-mono text-sm tracking-wider text-amber-200">
                                {generatedSecret}
                            </code>
                            <button
                                type="button"
                                onClick={() => copyText(generatedSecret, 'secret')}
                                className="rounded-lg bg-amber-500 px-3.5 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-amber-400"
                            >
                                {copiedField === 'secret' ? 'Copiada!' : 'Copiar senha'}
                            </button>
                        </div>
                    </section>
                )}

                <section className="rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-4 sm:p-5">
                    <h2 className="text-sm font-semibold text-zinc-100">Credencial dedicada de acesso</h2>
                    <p className="mt-1 text-xs text-zinc-400">
                        O servidor OPDS aceita exclusivamente esta credencial via HTTP Basic Auth. Sua senha de login do
                        MangaHub nunca é aceita nos endpoints OPDS.
                    </p>

                    {credential && (
                        <dl className="mt-4 grid grid-cols-1 gap-3 rounded-lg border border-zinc-800 bg-zinc-950/70 p-3 text-xs sm:grid-cols-3">
                            <div>
                                <dt className="text-zinc-500">Usuário ativo</dt>
                                <dd className="mt-0.5 font-mono text-zinc-100">{credential.username}</dd>
                            </div>
                            <div>
                                <dt className="text-zinc-500">Último uso</dt>
                                <dd className="mt-0.5 text-zinc-200">{formatDateTime(credential.lastUsedAt)}</dd>
                            </div>
                            <div>
                                <dt className="text-zinc-500">Atualizada em</dt>
                                <dd className="mt-0.5 text-zinc-200">{formatDateTime(credential.updatedAt)}</dd>
                            </div>
                        </dl>
                    )}

                    <Form action="/settings/opds" method="post" className="mt-4 flex flex-col gap-3">
                        {({ errors, processing }) => (
                            <>
                                <div>
                                    <label htmlFor="opds-username" className="block text-xs font-medium text-zinc-300">
                                        Usuário OPDS
                                    </label>
                                    <input
                                        id="opds-username"
                                        name="username"
                                        type="text"
                                        required
                                        minLength={3}
                                        maxLength={64}
                                        defaultValue={suggestedUsername}
                                        autoComplete="username"
                                        className="mt-1.5 w-full rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-zinc-100 focus:border-indigo-400 focus:outline-none sm:max-w-sm"
                                    />
                                    {errors.username && <p className="mt-1 text-xs text-rose-300">{errors.username}</p>}
                                </div>

                                <div className="flex flex-wrap items-center gap-2.5 pt-1">
                                    <button
                                        type="submit"
                                        disabled={processing}
                                        className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white transition hover:bg-indigo-400 disabled:opacity-60 sm:text-sm"
                                    >
                                        {processing
                                            ? 'Gerando...'
                                            : credential
                                              ? 'Rotacionar senha OPDS'
                                              : 'Gerar credencial OPDS'}
                                    </button>
                                </div>
                            </>
                        )}
                    </Form>

                    {credential && (
                        <Form action="/settings/opds" method="delete" className="mt-3 border-t border-zinc-800 pt-3">
                            {({ processing }) => (
                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3.5 py-1.5 text-xs font-medium text-rose-200 transition hover:bg-rose-500/20 disabled:opacity-60"
                                >
                                    {processing ? 'Revogando...' : 'Revogar credencial OPDS'}
                                </button>
                            )}
                        </Form>
                    )}
                </section>

                <section className="rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-4 sm:p-5">
                    <h2 className="text-sm font-semibold text-zinc-100">Como configurar no KOReader</h2>
                    <ol className="mt-2.5 list-decimal space-y-1.5 pl-5 text-xs leading-relaxed text-zinc-300 sm:text-sm">
                        <li>
                            No KOReader, abra o menu superior → <strong>Busca (lupa)</strong> →{' '}
                            <strong>Catálogo OPDS</strong>.
                        </li>
                        <li>
                            Toque em <strong>+</strong> para adicionar um catálogo e informe a URL acima (
                            <code className="text-indigo-300">{opdsUrl}</code>).
                        </li>
                        <li>
                            Preencha o <strong>usuário OPDS</strong> e a <strong>senha OPDS</strong> gerada acima.
                        </li>
                        <li>
                            Navegue por <strong>Minha Biblioteca</strong> ou <strong>Capítulos Recentes</strong> para
                            baixar os capítulos CBZ diretamente para o Kindle.
                        </li>
                    </ol>
                </section>
            </div>
        </AppLayout>
    );
}
