import { Head } from '@inertiajs/react';
import { type FormEvent, useEffect, useRef, useState } from 'react';

interface Props {
    maxFields: number;
    maxName: number;
    maxValue: number;
    modelReady: boolean;
}

interface Field {
    id: number;
    name: string;
    value: string;
}

interface Example {
    label: string;
    type: string;
    data: [name: string, value: string][];
}

interface Description {
    text: string;
    unverified: string[];
}

type Length = 'normal' | 'short';

const examples: Example[] = [
    {
        label: 'Машина',
        type: 'продажа автомобиля',
        data: [
            ['Марка', 'Toyota Camry'],
            ['Год', '2018'],
            ['Пробег', '87 000 км'],
            ['Двигатель', '2,5 л, бензин'],
            ['Коробка', 'автомат'],
            ['Цвет', 'белый'],
            ['Владельцев', '1'],
            ['Цена', '2 350 000 ₽'],
        ],
    },
    {
        label: 'Квартира',
        type: 'аренда квартиры',
        data: [
            ['Комнат', '2'],
            ['Площадь', '54 м²'],
            ['Этаж', '7 из 12'],
            ['Метро', 'Сокол, 6 минут пешком'],
            ['Мебель', 'есть'],
            ['Животные', 'можно'],
            ['Цена', '75 000 ₽ в месяц'],
            ['Залог', '75 000 ₽'],
        ],
    },
    {
        label: 'Телефон',
        type: 'продажа телефона',
        data: [
            ['Модель', 'iPhone 13'],
            ['Память', '128 ГБ'],
            ['Цвет', 'синий'],
            ['Аккумулятор', '86%'],
            ['Состояние', 'царапина на корпусе, экран целый'],
            ['Комплект', 'коробка и кабель'],
            ['Цена', '38 000 ₽'],
        ],
    },
    {
        label: 'Вакансия',
        type: 'вакансия',
        data: [
            ['Должность', 'бариста'],
            ['Город', 'Казань'],
            ['График', '2/2, с 8:00 до 20:00'],
            ['Зарплата', 'от 55 000 ₽'],
            ['Опыт', 'не нужен, обучаем'],
            ['Бонус', 'бесплатный кофе и обеды'],
        ],
    },
];

const languages = [
    ['ru', 'Русский'],
    ['en', 'Английский'],
] as const;

const tones = [
    ['neutral', 'Обычный'],
    ['friendly', 'Дружелюбный'],
    ['formal', 'Официальный'],
] as const;

const WORD_DELAY = 45;

const focusClass =
    'focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-blue-700 disabled:cursor-not-allowed disabled:opacity-50';
const inputClass = `min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white px-3 py-2 ${focusClass}`;
const buttonClass = `min-h-11 cursor-pointer rounded-lg border border-slate-400 bg-white px-4 py-2 font-semibold hover:border-slate-900 disabled:hover:border-slate-400 ${focusClass}`;
const primaryButtonClass = `min-h-11 cursor-pointer rounded-lg bg-slate-900 px-5 py-2 font-semibold text-white hover:bg-black ${focusClass}`;

const modelMissing = 'Модель ещё не скачана. Выполните команду model:download и перезапустите приложение.';

/** Keep "38 000 ₽" on one line. */
function withWholeNumbers(text: string): string {
    return text.replace(/(?<=\d) (?=\d|₽)/g, '\u00a0');
}

async function copyToClipboard(text: string): Promise<boolean> {
    try {
        await navigator.clipboard.writeText(text);

        return true;
    } catch {
        // Browsers only offer the clipboard over HTTPS and on localhost. Copying a selection works everywhere.
        const area = document.createElement('textarea');
        area.value = text;
        area.style.position = 'fixed';
        document.body.append(area);
        area.select();
        const copied = document.execCommand('copy');
        area.remove();

        return copied;
    }
}

function failureMessage(status: number): string {
    switch (status) {
        case 422:
            return 'Проверьте данные: нужен тип объявления и хотя бы одно заполненное поле.';
        case 429:
            return 'Сейчас слишком много запросов. Подождите немного и попробуйте снова.';
        case 502:
            return 'Не получилось написать текст, который точно совпадает с данными. Попробуйте ещё раз.';
        case 503:
            return modelMissing;
        default:
            return 'На сервере произошла ошибка. Попробуйте ещё раз.';
    }
}

export default function Create({ maxFields, maxName, maxValue, modelReady }: Props) {
    const nextId = useRef(0);
    const request = useRef<AbortController>(null);
    const result = useRef<HTMLElement>(null);
    const [type, setType] = useState(examples[0].type);
    const [language, setLanguage] = useState<string>('ru');
    const [tone, setTone] = useState<string>('neutral');
    const [fields, setFields] = useState<Field[]>(() => toFields(examples[0].data));
    const [description, setDescription] = useState<Description | null>(null);
    const [length, setLength] = useState<Length>('normal');
    const [visibleWords, setVisibleWords] = useState(0);
    const [working, setWorking] = useState(false);
    const [copied, setCopied] = useState(false);
    const [error, setError] = useState(modelReady ? '' : modelMissing);

    // Splitting after each space keeps the spaces, so joining the parts gives back the whole text.
    const words = description ? withWholeNumbers(description.text).split(/(?<=\s)/) : [];
    const writing = visibleWords < words.length;

    function toFields(data: Example['data']): Field[] {
        return data.map(([name, value]) => ({ id: nextId.current++, name, value }));
    }

    useEffect(() => () => request.current?.abort(), []);

    // On a phone the text is below the form, so bring it into view.
    useEffect(() => {
        if (description || error) {
            result.current?.scrollIntoView({ block: 'nearest' });
        }
    }, [description, error]);

    useEffect(() => {
        if (!writing) {
            return;
        }

        const timer = setTimeout(() => setVisibleWords((count) => count + 1), WORD_DELAY);

        return () => clearTimeout(timer);
    }, [writing, visibleWords]);

    function change(id: number, changes: Partial<Field>) {
        setFields(fields.map((field) => (field.id === id ? { ...field, ...changes } : field)));
    }

    function show(example: Example) {
        setType(example.type);
        setFields(toFields(example.data));
    }

    async function describe(requested: Length, except?: string) {
        request.current?.abort();
        const current = new AbortController();
        request.current = current;

        setError('');
        setCopied(false);
        setWorking(true);

        const filled = fields.filter((field) => field.name.trim() && field.value.trim());

        try {
            const response = await fetch('/api/describe', {
                method: 'POST',
                headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    type,
                    language,
                    tone,
                    length: requested,
                    except,
                    data: Object.fromEntries(filled.map((field) => [field.name.trim(), field.value.trim()])),
                }),
                signal: current.signal,
            });

            if (!response.ok) {
                setError(failureMessage(response.status));
                return;
            }

            const written = (await response.json()) as Description;
            const animate = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
            setDescription(written);
            setLength(requested);
            setVisibleWords(animate ? 0 : Number.MAX_SAFE_INTEGER);
        } catch {
            if (!current.signal.aborted) {
                setError('Нет связи с сервером. Проверьте, что приложение запущено.');
            }
        } finally {
            if (request.current === current) {
                setWorking(false);
            }
        }
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        void describe('normal');
    }

    async function copy(text: string) {
        setError('');

        if (await copyToClipboard(text)) {
            setCopied(true);
        } else {
            setError('Не получилось скопировать. Выделите текст и скопируйте его вручную.');
        }
    }

    return (
        <>
            <Head title="Текст объявления" />

            <div className="min-h-screen bg-slate-200 px-5 py-10 text-[17px] text-slate-900">
                <main className="mx-auto flex max-w-[1080px] flex-col gap-6">
                    <header className="flex flex-col gap-1.5">
                        <h1 className="text-[34px] leading-tight font-semibold tracking-tight">Текст объявления</h1>
                        <p className="max-w-[60ch] text-slate-600">
                            Впишите данные о чём угодно, и модель напишет по ним текст.
                        </p>
                    </header>

                    <div className="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
                        <form onSubmit={submit} className="flex flex-col gap-5 rounded-xl bg-white p-5 sm:p-6">
                            <div className="flex flex-col gap-2">
                                <span id="examples" className="text-slate-600">
                                    Заполнить примером
                                </span>
                                <div role="group" aria-labelledby="examples" className="flex flex-wrap gap-2">
                                    {examples.map((example) => (
                                        <button
                                            key={example.label}
                                            type="button"
                                            className={buttonClass}
                                            onClick={() => show(example)}
                                        >
                                            {example.label}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <label className="flex flex-col gap-1.5 font-semibold">
                                Тип объявления
                                <input
                                    required
                                    maxLength={100}
                                    value={type}
                                    placeholder="продажа велосипеда"
                                    className={`${inputClass} font-normal`}
                                    onChange={(event) => setType(event.target.value)}
                                />
                            </label>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <label className="flex flex-col gap-1.5 font-semibold">
                                    Язык
                                    <select
                                        value={language}
                                        className={`${inputClass} font-normal`}
                                        onChange={(event) => setLanguage(event.target.value)}
                                    >
                                        {languages.map(([value, label]) => (
                                            <option key={value} value={value}>
                                                {label}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                                <label className="flex flex-col gap-1.5 font-semibold">
                                    Тон
                                    <select
                                        value={tone}
                                        className={`${inputClass} font-normal`}
                                        onChange={(event) => setTone(event.target.value)}
                                    >
                                        {tones.map(([value, label]) => (
                                            <option key={value} value={value}>
                                                {label}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                            </div>

                            <fieldset className="flex flex-col gap-2">
                                <legend className="mb-1.5 font-semibold">Данные</legend>
                                {fields.map((field, index) => (
                                    <div
                                        key={field.id}
                                        className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_2.75rem] gap-2"
                                    >
                                        <input
                                            aria-label={`Название поля ${index + 1}`}
                                            placeholder="Название"
                                            maxLength={maxName}
                                            value={field.name}
                                            className={inputClass}
                                            onChange={(event) => change(field.id, { name: event.target.value })}
                                        />
                                        <input
                                            aria-label={field.name || `Значение поля ${index + 1}`}
                                            placeholder="Значение"
                                            maxLength={maxValue}
                                            value={field.value}
                                            className={inputClass}
                                            onChange={(event) => change(field.id, { value: event.target.value })}
                                        />
                                        <button
                                            type="button"
                                            aria-label={`Удалить поле «${field.name || index + 1}»`}
                                            className={`min-h-11 cursor-pointer rounded-lg text-2xl leading-none text-slate-600 hover:bg-slate-100 hover:text-slate-900 ${focusClass}`}
                                            onClick={() => setFields(fields.filter((other) => other.id !== field.id))}
                                        >
                                            ×
                                        </button>
                                    </div>
                                ))}
                                <button
                                    type="button"
                                    disabled={fields.length >= maxFields}
                                    className={`${buttonClass} self-start`}
                                    onClick={() => setFields([...fields, ...toFields([['', '']])])}
                                >
                                    Добавить поле
                                </button>
                            </fieldset>

                            <button type="submit" disabled={working} className={primaryButtonClass}>
                                {working ? 'Пишу…' : 'Написать текст'}
                            </button>
                        </form>

                        <section
                            ref={result}
                            aria-label="Готовый текст"
                            className="flex flex-col gap-4 rounded-xl bg-white p-5 sm:p-6 lg:sticky lg:top-6"
                        >
                            {error && (
                                <p role="alert" className="font-semibold text-red-800">
                                    {error}
                                </p>
                            )}

                            {description ? (
                                <>
                                    {/* Screen readers get the whole text at once instead of word by word. */}
                                    <p role="status" className="sr-only">
                                        {working ? 'Пишу текст' : description.text}
                                    </p>
                                    <p
                                        aria-hidden={writing}
                                        className={`min-h-40 text-xl leading-relaxed ${working ? 'opacity-50' : ''}`}
                                    >
                                        {words.slice(0, visibleWords).join('')}
                                    </p>

                                    {description.unverified.length > 0 && !writing && (
                                        <p className="rounded-lg bg-amber-100 px-4 py-3 text-amber-950">
                                            Проверьте, этого нет в данных: {description.unverified.join(', ')}
                                        </p>
                                    )}

                                    <div className="flex flex-wrap gap-2.5">
                                        <button
                                            type="button"
                                            disabled={working || writing}
                                            className={buttonClass}
                                            onClick={() => void describe(length, description.text)}
                                        >
                                            Ещё вариант
                                        </button>
                                        <button
                                            type="button"
                                            disabled={working || writing}
                                            className={buttonClass}
                                            onClick={() => void describe('short', description.text)}
                                        >
                                            Короче
                                        </button>
                                        <button
                                            type="button"
                                            disabled={working || writing}
                                            className={buttonClass}
                                            onClick={() => void copy(description.text)}
                                        >
                                            {copied ? 'Скопировано' : 'Скопировать'}
                                        </button>
                                    </div>
                                </>
                            ) : (
                                <p role="status" className="min-h-40 text-slate-600">
                                    {working ? 'Пишу текст…' : 'Здесь появится текст объявления.'}
                                </p>
                            )}
                        </section>
                    </div>
                </main>
            </div>
        </>
    );
}
