import type { ReactNode } from 'react';

interface StatePanelProps {
    tone?: 'neutral' | 'error' | 'warning';
    title: string;
    description?: string;
    action?: ReactNode;
}

const TONE_CLASSES = {
    neutral: 'border-zinc-800 bg-zinc-900/70 text-zinc-200',
    error: 'border-rose-500/30 bg-rose-500/10 text-rose-100',
    warning: 'border-amber-500/30 bg-amber-500/10 text-amber-100',
};

export default function StatePanel({ tone = 'neutral', title, description, action }: StatePanelProps) {
    return (
        <section
            role={tone === 'error' ? 'alert' : 'status'}
            className={`rounded-xl border p-5 text-center sm:p-6 ${TONE_CLASSES[tone]}`}
        >
            <h2 className="text-sm font-semibold sm:text-base">{title}</h2>
            {description && <p className="mx-auto mt-1.5 max-w-xl text-xs opacity-85 sm:text-sm">{description}</p>}
            {action && <div className="mt-4 flex justify-center">{action}</div>}
        </section>
    );
}
