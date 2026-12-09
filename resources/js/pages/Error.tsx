import { Link } from '@inertiajs/react';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <div className="flex min-h-screen flex-col items-center justify-center gap-4 bg-zinc-950 px-6 text-zinc-100">
            <main className="flex items-center gap-4 text-zinc-400">
                <span className="border-r border-zinc-800 pr-4 text-lg font-semibold text-white">{error.status}</span>
                <p className="text-sm">{error.message}</p>
            </main>
            <Link
                href="/"
                className="rounded-lg border border-zinc-800 bg-zinc-900 px-3.5 py-1.5 text-xs font-medium text-zinc-200 hover:border-zinc-700 hover:text-white"
            >
                Voltar ao início
            </Link>
        </div>
    );
}
