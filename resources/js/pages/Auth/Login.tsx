import { Form, Head, Link, usePage } from '@inertiajs/react';
import { useState } from 'react';

import type { SharedProps } from '../../types/auth';

export default function Login() {
    const { allowRegistration, name, status } = usePage<SharedProps>().props;
    const [showPassword, setShowPassword] = useState(false);

    return (
        <>
            <Head title={`Entrar · ${name}`} />

            <div className="flex min-h-screen items-center justify-center bg-zinc-950 px-4 py-8 text-zinc-100">
                <main className="w-full max-w-sm rounded-xl border border-zinc-800 bg-zinc-900 p-6 shadow-lg">
                    <header className="mb-6">
                        <p className="text-xs font-medium tracking-wider text-zinc-400 uppercase">{name}</p>
                        <h1 className="mt-1 text-xl font-semibold text-white">Entrar</h1>
                    </header>

                    {status && (
                        <div
                            role="status"
                            className="mb-4 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-sm text-emerald-200"
                        >
                            {status}
                        </div>
                    )}

                    <Form action="/login" method="post" className="flex flex-col gap-4">
                        {({ errors, processing }) => (
                            <>
                                <div className="flex flex-col gap-1.5">
                                    <label htmlFor="email" className="text-sm font-medium text-zinc-200">
                                        E-mail
                                    </label>
                                    <input
                                        id="email"
                                        name="email"
                                        type="email"
                                        autoComplete="username"
                                        spellCheck={false}
                                        enterKeyHint="next"
                                        required
                                        className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-white placeholder:text-zinc-500 focus:border-indigo-400 focus:outline-none"
                                        placeholder="voce@exemplo.com"
                                    />
                                    {errors.email && (
                                        <p role="alert" className="text-xs text-rose-400">
                                            {errors.email}
                                        </p>
                                    )}
                                </div>

                                <div className="flex flex-col gap-1.5">
                                    <div className="flex items-center justify-between">
                                        <label htmlFor="password" className="text-sm font-medium text-zinc-200">
                                            Senha
                                        </label>
                                        <button
                                            type="button"
                                            onClick={() => setShowPassword((value) => !value)}
                                            aria-pressed={showPassword}
                                            className="text-xs text-zinc-400 hover:text-zinc-200"
                                        >
                                            {showPassword ? 'Ocultar senha' : 'Mostrar senha'}
                                        </button>
                                    </div>
                                    <input
                                        id="password"
                                        name="password"
                                        type={showPassword ? 'text' : 'password'}
                                        autoComplete="current-password"
                                        enterKeyHint="done"
                                        required
                                        className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-white placeholder:text-zinc-500 focus:border-indigo-400 focus:outline-none"
                                    />
                                    {errors.password && (
                                        <p role="alert" className="text-xs text-rose-400">
                                            {errors.password}
                                        </p>
                                    )}
                                </div>

                                <label htmlFor="remember" className="flex items-center gap-2 text-sm text-zinc-300">
                                    <input
                                        id="remember"
                                        name="remember"
                                        type="checkbox"
                                        value="true"
                                        className="size-4 rounded border-zinc-700 bg-zinc-950 accent-indigo-500"
                                    />
                                    Manter sessão ativa
                                </label>

                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="mt-1 rounded-lg bg-indigo-500 px-4 py-2 text-sm font-medium text-white transition hover:bg-indigo-400 disabled:opacity-60"
                                >
                                    {processing ? 'Entrando...' : 'Entrar'}
                                </button>
                            </>
                        )}
                    </Form>

                    {allowRegistration && (
                        <p className="mt-5 text-center text-sm text-zinc-400">
                            Ainda não tem conta?{' '}
                            <Link href="/register" className="font-medium text-indigo-400 hover:text-indigo-300">
                                Criar conta
                            </Link>
                        </p>
                    )}
                </main>
            </div>
        </>
    );
}
