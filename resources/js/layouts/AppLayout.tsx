import { Form, Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { SharedProps } from '../types/auth';

interface AppLayoutProps {
    title: string;
    children: ReactNode;
}

const NAV_ITEMS = [
    { href: '/', label: 'Biblioteca', match: (url: string) => url === '/' || url.startsWith('/?') },
    {
        href: '/releases',
        label: 'Releases',
        match: (url: string) => url.startsWith('/releases'),
    },
    {
        href: '/catalog',
        label: 'Explorar',
        match: (url: string) => url.startsWith('/catalog') || url.startsWith('/mangas'),
    },
    {
        href: '/downloads',
        label: 'Downloads',
        match: (url: string) => url.startsWith('/downloads'),
    },
    { href: '/sources', label: 'Fontes', match: (url: string) => url.startsWith('/sources') },
    { href: '/settings/opds', label: 'OPDS', match: (url: string) => url.startsWith('/settings/opds') },
];

export default function AppLayout({ title, children }: AppLayoutProps) {
    const page = usePage<SharedProps>();
    const { auth, name } = page.props;
    const toast = page.flash?.toast;
    const flashError = page.flash?.error;

    return (
        <>
            <Head title={`${title} · ${name}`} />

            <div className="min-h-screen bg-zinc-950 text-zinc-100">
                <header className="sticky top-0 z-30 border-b border-zinc-800/90 bg-zinc-950/90 backdrop-blur">
                    <div className="mx-auto flex max-w-7xl items-center justify-between gap-3 px-3 py-2.5 sm:px-6">
                        <div className="flex items-center gap-4 sm:gap-6">
                            <Link
                                href="/"
                                className="flex items-center gap-2 text-sm font-semibold tracking-tight text-white"
                            >
                                <span className="inline-flex size-6 items-center justify-center rounded-md bg-indigo-500 text-xs font-bold text-white">
                                    M
                                </span>
                                <span>{name}</span>
                            </Link>

                            <nav aria-label="Navegação principal" className="flex items-center gap-1">
                                {NAV_ITEMS.map((item) => {
                                    const active = item.match(page.url);
                                    return (
                                        <Link
                                            key={item.href}
                                            href={item.href}
                                            aria-current={active ? 'page' : undefined}
                                            className={
                                                active
                                                    ? 'rounded-md bg-zinc-800 px-2.5 py-1.5 text-xs font-medium text-white sm:text-sm'
                                                    : 'rounded-md px-2.5 py-1.5 text-xs font-medium text-zinc-400 transition hover:bg-zinc-900 hover:text-zinc-100 sm:text-sm'
                                            }
                                        >
                                            {item.label}
                                        </Link>
                                    );
                                })}
                            </nav>
                        </div>

                        {auth && (
                            <div className="flex items-center gap-2 sm:gap-3">
                                <span className="hidden max-w-40 truncate text-xs text-zinc-400 sm:inline">
                                    {auth.name}
                                </span>
                                <Form action="/logout" method="post">
                                    {({ processing }) => (
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs font-medium text-zinc-300 transition hover:border-zinc-700 hover:text-white disabled:opacity-60"
                                        >
                                            Sair
                                        </button>
                                    )}
                                </Form>
                            </div>
                        )}
                    </div>
                </header>

                <main className="mx-auto max-w-7xl px-3 py-4 sm:px-6 sm:py-6">
                    {typeof toast === 'string' && (
                        <div
                            role="status"
                            className="mb-4 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2.5 text-sm text-emerald-200"
                        >
                            {toast}
                        </div>
                    )}

                    {typeof flashError === 'string' && (
                        <div
                            role="alert"
                            className="mb-4 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-sm text-rose-200"
                        >
                            {flashError}
                        </div>
                    )}

                    {children}
                </main>
            </div>
        </>
    );
}
