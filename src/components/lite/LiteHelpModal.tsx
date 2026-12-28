import React from 'react';
import { HelpCircle, X } from 'lucide-react';

interface LiteHelpModalProps {
  onClose: () => void;
}

const HELP_ITEMS: { title: string; text: string }[] = [
  {
    title: 'Как найти и включить фильм',
    text: 'Напишите название в строке поиска сверху и нажмите «Найти». Чтобы сразу посмотреть — нажмите голубую кнопку «Смотреть» (для сериала — «Серии»). Нажмите на постер, чтобы открыть трейлер.',
  },
  {
    title: 'Что значат «Быстро», «Средне», «Медленно»',
    text: 'Это скорость загрузки фильма от других людей. Если написано «Быстро» (зелёный) — кино запустится почти сразу и без остановок.',
  },
  {
    title: 'Как смотреть на телевизоре',
    text: 'Нажмите «На ТВ» и выберите свой телевизор. Сверху появится пульт: можно ставить паузу, перематывать, менять звук, субтитры, размер экрана и громкость.',
  },
  {
    title: 'Музыка, текст и клипы без видео',
    text: 'В разделе «Музыка» нажмите «Текст», чтобы открыть слова песни справа. В «Видеоклипах» кнопка «Как аудио» включает только звук в фоне.',
  },
  {
    title: 'Зачем нужны VPN и кнопка «Избранное»',
    text: 'Если обложки или поиск перестали загружаться — нажмите зелёную/серую кнопку VPN сверху. Нажимайте звёздочку рядом с фильмом, песней или клипом, чтобы сохранить их в «Избранное».',
  },
  {
    title: 'Если случайно сбили вид или не хватает места',
    text: 'В «Настройках» можно зафиксировать колонки от перетаскивания и изменить размер текста и постеров. Если сверху появилось предупреждение «Мало места на диске», откройте «Загрузки» и удалите ненужные файлы.',
  },
];

export const LiteHelpModal: React.FC<LiteHelpModalProps> = ({ onClose }) => (
  <div className="lite-modal-overlay" role="dialog" aria-modal="true" aria-label="Помощь" onClick={onClose}>
    <div className="lite-modal-card" onClick={(e) => e.stopPropagation()}>
      <div className="lite-modal-head">
        <h2 className="lite-tv-modal-title">
          <HelpCircle size={22} />
          <span>Как пользоваться программой</span>
        </h2>
        <button type="button" className="lite-modal-close" onClick={onClose} aria-label="Закрыть помощь">
          <X size={20} />
        </button>
      </div>
      <div className="lite-help-list">
        {HELP_ITEMS.map((item) => (
          <div key={item.title} className="lite-help-item">
            <strong>{item.title}</strong>
            <p>{item.text}</p>
          </div>
        ))}
      </div>
      <div className="lite-modal-actions">
        <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onClose}>
          Понятно
        </button>
      </div>
    </div>
  </div>
);
