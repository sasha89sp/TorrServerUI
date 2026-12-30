import type {
  ColumnDataType,
  ColumnGroup,
  ColumnPin,
  ColumnSpec,
  HeatmapRule,
  SummaryOp,
} from '../types/tableV2';

function col(
  index: number,
  id: string,
  group: ColumnGroup,
  label: string,
  dataType: ColumnDataType,
  defaultWidth: number,
  minWidth: number,
  priority: 1 | 2 | 3 | 4,
  sortable: boolean,
  filterable: boolean,
  groupable: boolean,
  editable: boolean,
  heatmapRule: HeatmapRule,
  summaryOp: SummaryOp,
  pinDefault: ColumnPin,
  rightAlign: boolean,
  mono: boolean
): ColumnSpec {
  return {
    index, id, group, label, dataType, defaultWidth, minWidth, priority,
    sortable, filterable, groupable, editable, heatmapRule, summaryOp,
    pinDefault, rightAlign, mono,
  };
}

function act(
  index: number,
  id: string,
  label: string,
  actionGlyph: string,
  defaultWidth: number,
  pinDefault: ColumnPin = 'none'
): ColumnSpec {
  return {
    index, id, group: 'action', label, dataType: 'action_btn',
    defaultWidth, minWidth: 34, priority: 2,
    sortable: false, filterable: false, groupable: false, editable: false,
    heatmapRule: 'none', summaryOp: 'none', pinDefault, rightAlign: false, mono: false,
    actionGlyph,
  };
}

export const COLUMN_GROUP_LABELS: Record<'all' | ColumnGroup, string> = {
  all: 'Все (139)',
  general: 'Общие (25)',
  video: 'Видео (23)',
  audio: 'Аудио (18)',
  torrent_p2p: 'Торренты и P2P (36)',
  action: 'Действия (37)',
};

/** Group A: Общие и гигиена библиотеки (25: #1..#25) */
export const GENERAL_COLUMNS: ColumnSpec[] = [
  col(1, 'select_cb', 'general', '', 'checkbox', 34, 32, 1, false, false, false, true, 'none', 'count_true', 'left', false, false),
  col(2, 'poster', 'general', 'Постер', 'poster', 44, 34, 1, false, true, false, false, 'none', 'count_true', 'left', false, false),
  col(3, 'position', 'general', '#', 'integer', 44, 36, 3, true, false, false, false, 'none', 'count', 'none', true, true),
  col(4, 'title', 'general', 'Название', 'title', 300, 180, 1, true, true, false, true, 'none', 'count', 'left', false, false),
  col(5, 'media_type', 'general', 'Тип', 'badge', 86, 68, 2, true, true, true, false, 'none', 'none', 'none', false, false),
  col(6, 'status', 'general', 'Статус', 'status', 118, 84, 1, true, true, true, false, 'none', 'none', 'none', false, false),
  col(7, 'pause_reason', 'general', 'Причина паузы', 'badge', 118, 82, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(8, 'file_state', 'general', 'Состояние файла', 'badge', 126, 86, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(9, 'date', 'general', 'Дата', 'date', 98, 80, 2, true, true, true, false, 'none', 'max', 'none', true, true),
  col(10, 'duration', 'general', 'Длительность', 'duration', 88, 68, 3, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(11, 'time_left', 'general', 'Осталось времени', 'duration', 98, 72, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(12, 'playlist', 'general', 'Плейлист', 'badge', 108, 78, 3, true, true, true, true, 'none', 'none', 'none', false, false),
  col(13, 'user_tags', 'general', 'Теги / Коллекции', 'text', 136, 90, 4, false, true, true, true, 'none', 'none', 'none', false, false),
  col(14, 'my_rating', 'general', 'Мой рейтинг', 'rating_stars', 94, 78, 3, true, true, true, true, 'rating_kp_amber', 'avg', 'none', false, false),
  col(15, 'note', 'general', 'Заметка', 'text', 150, 96, 3, true, true, false, true, 'none', 'none', 'none', false, false),
  col(16, 'raw_filename', 'general', 'Имя файла', 'path', 210, 120, 4, true, true, false, false, 'none', 'none', 'none', false, true),
  col(17, 'file_ext', 'general', 'Расширение', 'badge', 78, 56, 4, true, true, true, false, 'none', 'none', 'none', false, true),
  col(18, 'edition', 'general', 'Версия / Издание', 'text', 146, 96, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(19, 'has_cover', 'general', 'Обложка', 'bool_icon', 68, 52, 4, true, true, true, false, 'none', 'count_true', 'none', false, false),
  col(20, 'duplicate_flag', 'general', 'Дубликат', 'badge', 86, 62, 4, true, true, true, false, 'none', 'count_true', 'none', false, false),
  col(21, 'integrity', 'general', 'Целостность', 'status', 108, 82, 4, true, true, true, false, 'error_danger', 'none', 'none', false, false),
  col(22, 'webdav_sync', 'general', 'Синхр. WebDAV', 'status', 112, 82, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(23, 'devices', 'general', 'Устройства', 'badge', 108, 78, 4, false, true, true, false, 'none', 'none', 'none', false, false),
  col(24, 'file_modified', 'general', 'Дата изменения', 'date', 104, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(25, 'error_message', 'general', 'Ошибка / Сообщение', 'text', 180, 110, 3, true, true, false, false, 'error_danger', 'count', 'none', false, false),
];

/** Group B: Видео, кино и метаданные (23: #26..#48) */
export const VIDEO_COLUMNS: ColumnSpec[] = [
  col(26, 'release', 'video', 'Релиз / Студия', 'text', 165, 110, 2, true, true, true, false, 'none', 'none', 'none', false, false),
  col(27, 'orig_title', 'video', 'Оригинальное название', 'text', 175, 110, 4, true, true, false, false, 'none', 'none', 'none', false, false),
  col(28, 'director', 'video', 'Режиссёр / Автор', 'text', 138, 92, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(29, 'year', 'video', 'Год', 'integer', 58, 48, 3, true, true, true, false, 'none', 'none', 'none', true, true),
  col(30, 'country', 'video', 'Страна', 'text', 98, 68, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(31, 'genre', 'video', 'Жанр / Теги', 'text', 132, 86, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(32, 'age_rating', 'video', 'Возраст', 'badge', 64, 48, 4, true, true, true, false, 'none', 'none', 'none', false, true),
  col(33, 'season_episodes', 'video', 'Серии', 'badge', 68, 52, 2, true, true, true, false, 'none', 'none', 'none', false, true),
  col(34, 'audio_tracks', 'video', 'Озвучка / Дорожки', 'text', 142, 92, 3, false, true, true, false, 'none', 'none', 'none', false, false),
  col(35, 'subtitles', 'video', 'Субтитры', 'badge', 86, 60, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(36, 'quality', 'video', 'Качество', 'badge', 98, 72, 2, true, true, true, false, 'none', 'none', 'none', false, true),
  col(37, 'hdr_profile', 'video', 'HDR / Профиль', 'badge', 96, 68, 3, true, true, true, false, 'audio_flac_teal', 'none', 'none', false, true),
  col(38, 'video_codec', 'video', 'Видеокодек', 'badge', 106, 76, 3, true, true, true, false, 'none', 'none', 'none', false, true),
  col(39, 'video_bitrate', 'video', 'Видеобитрейт', 'float', 96, 72, 4, true, false, false, false, 'none', 'avg', 'none', true, true),
  col(40, 'kp', 'video', 'КП', 'float', 58, 48, 2, true, true, false, false, 'rating_kp_amber', 'avg', 'none', true, true),
  col(41, 'imdb', 'video', 'IMDb', 'float', 58, 48, 2, true, true, false, false, 'rating_imdb_cyan', 'avg', 'none', true, true),
  col(42, 'library', 'video', 'Библ.', 'bool_icon', 58, 48, 2, true, true, true, false, 'none', 'count_true', 'none', false, false),
  col(43, 'watched', 'video', 'Просмотр', 'bool_icon', 74, 58, 2, true, true, true, true, 'none', 'count_true', 'none', false, false),
  col(44, 'resume_pos', 'video', 'Позиция / Серия', 'text', 112, 82, 3, true, false, false, false, 'none', 'none', 'none', true, true),
  col(45, 'launch_count', 'video', 'Запусков', 'integer', 72, 56, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(46, 'rec', 'video', 'Реком.', 'badge', 96, 74, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(47, 'files_count', 'video', 'Файлов / Треков', 'integer', 88, 64, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(48, 'description', 'video', 'Описание', 'text', 210, 120, 4, false, true, false, false, 'none', 'none', 'none', false, false),
];

/** Group C: Аудио, музыка и «Моя волна» (18: #49..#66) */
export const AUDIO_COLUMNS: ColumnSpec[] = [
  col(49, 'artist', 'audio', 'Исполнитель', 'text', 148, 96, 2, true, true, true, true, 'none', 'none', 'none', false, false),
  col(50, 'album', 'audio', 'Альбом', 'text', 148, 96, 3, true, true, true, true, 'none', 'none', 'none', false, false),
  col(51, 'track_no', 'audio', '№ трека / Диск', 'text', 78, 60, 4, true, false, false, false, 'none', 'none', 'none', true, true),
  col(52, 'audio_codec', 'audio', 'Аудиоформат', 'badge', 92, 68, 2, true, true, true, false, 'audio_flac_teal', 'none', 'none', false, true),
  col(53, 'audio_bitrate', 'audio', 'Битрейт аудио', 'integer', 88, 68, 3, true, true, false, false, 'none', 'avg', 'none', true, true),
  col(54, 'sample_rate', 'audio', 'Частота / Бит', 'text', 108, 82, 4, true, true, true, false, 'audio_flac_teal', 'none', 'none', true, true),
  col(55, 'audio_source', 'audio', 'Источник аудио', 'badge', 126, 86, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(56, 'replay_gain', 'audio', 'ReplayGain', 'float', 82, 64, 4, true, false, false, false, 'none', 'avg', 'none', true, true),
  col(57, 'bpm', 'audio', 'BPM', 'integer', 56, 46, 4, true, true, true, false, 'none', 'avg', 'none', true, true),
  col(58, 'music_key', 'audio', 'Тональность', 'badge', 78, 60, 4, true, true, true, false, 'none', 'none', 'none', false, true),
  col(59, 'mood', 'audio', 'Настроение / Волна', 'badge', 120, 84, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(60, 'reaction', 'audio', 'Реакция', 'badge', 74, 56, 3, true, true, true, true, 'none', 'none', 'none', false, false),
  col(61, 'play_count', 'audio', 'Прослушиваний', 'integer', 92, 68, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(62, 'last_played', 'audio', 'Последнее просл.', 'date', 108, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(63, 'audio_cache', 'audio', 'Офлайн-кэш', 'status', 126, 88, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(64, 'has_lyrics', 'audio', 'Текст песни', 'bool_icon', 76, 56, 4, true, true, true, false, 'none', 'count_true', 'none', false, false),
  col(65, 'queue_pos', 'audio', 'Позиция в очереди', 'integer', 86, 62, 4, true, false, false, true, 'none', 'none', 'none', true, true),
  col(66, 'curator', 'audio', 'Автор / Куратор', 'text', 124, 86, 4, true, true, true, false, 'none', 'none', 'none', false, false),
];

/** Group D: Торрент-трекеры, офлайн и P2P (36: #67..#102) */
export const TORRENT_P2P_COLUMNS: ColumnSpec[] = [
  col(67, 'tracker', 'torrent_p2p', 'Трекер', 'badge', 92, 70, 2, true, true, true, false, 'none', 'none', 'none', false, false),
  col(68, 'tracker_cat', 'torrent_p2p', 'Раздел трекера', 'text', 128, 86, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(69, 'uploader', 'torrent_p2p', 'Автор / Релизёр', 'text', 124, 86, 4, true, true, true, false, 'none', 'none', 'none', false, false),
  col(70, 'seeds', 'torrent_p2p', 'Сиды', 'integer', 80, 64, 1, true, true, false, false, 'seeds_amber', 'max', 'none', true, true),
  col(71, 'leechers', 'torrent_p2p', 'Личи', 'integer', 68, 56, 3, true, true, false, false, 'none', 'sum', 'none', true, true),
  col(72, 'peers', 'torrent_p2p', 'Пиры', 'text', 84, 64, 2, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(73, 'p2p_active_peers', 'torrent_p2p', 'Активные пиры P2P', 'integer', 98, 72, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(74, 'completed_count', 'torrent_p2p', 'Скачали', 'integer', 72, 56, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(75, 'availability', 'torrent_p2p', 'Доступность', 'percent', 88, 66, 4, true, false, false, false, 'progress_cyan', 'avg', 'none', true, true),
  col(76, 'speed_dl', 'torrent_p2p', 'Скорость ↓', 'sparkline_speed', 108, 78, 2, true, false, false, false, 'speed_green', 'sum', 'none', true, true),
  col(77, 'speed_ul', 'torrent_p2p', 'Скорость ↑', 'sparkline_speed', 108, 78, 3, true, false, false, false, 'speed_green', 'sum', 'none', true, true),
  col(78, 'size', 'torrent_p2p', 'Размер', 'bytes', 98, 78, 1, true, true, false, false, 'size_violet_8gb', 'sum', 'none', true, true),
  col(79, 'downloaded_bytes', 'torrent_p2p', 'Скачано', 'bytes', 88, 70, 3, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(80, 'dl_of_size', 'torrent_p2p', 'Скачано / Размер', 'text', 134, 104, 3, true, false, false, false, 'none', 'none', 'none', true, true),
  col(81, 'uploaded_total', 'torrent_p2p', 'Отдано всего', 'bytes', 94, 72, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(82, 'uploaded_session', 'torrent_p2p', 'Отдано за сессию', 'bytes', 104, 76, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(83, 'remaining_bytes', 'torrent_p2p', 'Осталось', 'bytes', 86, 68, 3, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(84, 'progress', 'torrent_p2p', 'Прогресс %', 'progress_bar', 92, 66, 2, true, false, false, false, 'progress_cyan', 'avg', 'none', true, true),
  col(85, 'eta', 'torrent_p2p', 'ETA', 'duration', 72, 56, 3, true, false, false, false, 'none', 'max', 'none', true, true),
  col(86, 'ratio', 'torrent_p2p', 'Ratio', 'ratio', 72, 56, 3, true, false, false, false, 'ratio_health', 'ratio', 'none', true, true),
  col(87, 'engine', 'torrent_p2p', 'Движок', 'badge', 96, 72, 3, true, true, true, false, 'none', 'none', 'none', false, false),
  col(88, 'ram', 'torrent_p2p', 'RAM', 'bytes', 74, 58, 3, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(89, 'priority', 'torrent_p2p', 'Приоритет', 'badge', 92, 70, 3, true, true, true, true, 'none', 'none', 'none', false, false),
  col(90, 'hash_status', 'torrent_p2p', 'Статус хэша', 'status', 102, 76, 4, true, true, true, false, 'error_danger', 'none', 'none', false, false),
  col(91, 'seed_limit', 'torrent_p2p', 'Лимит сидирования', 'text', 114, 82, 4, true, false, false, true, 'none', 'none', 'none', true, true),
  col(92, 'activity_time', 'torrent_p2p', 'Активность', 'duration', 88, 66, 4, true, false, false, false, 'none', 'sum', 'none', true, true),
  col(93, 'published_at', 'torrent_p2p', 'Дата публикации', 'date', 106, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(94, 'added_at', 'torrent_p2p', 'Дата добавления', 'date', 106, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(95, 'updated_at', 'torrent_p2p', 'Дата обновления', 'date', 106, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(96, 'finished_at', 'torrent_p2p', 'Дата завершения', 'date', 106, 78, 4, true, true, false, false, 'none', 'max', 'none', true, true),
  col(97, 'announce_status', 'torrent_p2p', 'Announce / Трекеры', 'text', 126, 86, 4, true, true, false, false, 'none', 'none', 'none', false, true),
  col(98, 'privacy_mode', 'torrent_p2p', 'Private / DHT / PEX', 'badge', 112, 82, 4, true, true, true, false, 'none', 'none', 'none', false, true),
  col(99, 'lan_url', 'torrent_p2p', 'LAN-ссылка', 'path', 150, 96, 4, false, false, false, false, 'none', 'none', 'none', false, true),
  col(100, 'infohash', 'torrent_p2p', 'Infohash', 'hash', 96, 72, 4, true, true, false, false, 'none', 'none', 'none', false, true),
  col(101, 'magnet_url', 'torrent_p2p', 'Magnet / Тема', 'path', 160, 96, 4, false, true, false, false, 'none', 'none', 'none', false, true),
  col(102, 'disk_path', 'torrent_p2p', 'Путь на диске', 'path', 185, 110, 4, true, true, false, false, 'none', 'none', 'none', false, true),
];

/** Group E: Отдельные столбцы действий (37: #103..#139, 34–40 px) */
export const ACTION_COLUMNS: ColumnSpec[] = [
  act(103, 'act_play', 'Смотреть / Слушать / Открыть', 'play', 38),
  act(104, 'act_pause', 'Пауза / Продолжить', 'pause', 36),
  act(105, 'act_seed', 'Раздавать / Стоп (P2P)', 'arrow-up-down', 36),
  act(106, 'act_tv', 'На ТВ (DLNA)', 'tv', 38),
  act(107, 'act_lan', 'LAN HTTP ссылка', 'link', 40),
  act(108, 'act_download', 'Скачать / Кэшировать', 'download', 36),
  act(109, 'act_copy_magnet', 'Копировать Magnet / P2P', 'hash', 36),
  act(110, 'act_open_web', 'Открыть в сети / теме', 'external', 36),
  act(111, 'act_share', 'Поделиться', 'share', 36),
  act(112, 'act_reveal', 'Показать в папке', 'folder', 36),
  act(113, 'act_favorite', 'Избранное', 'star', 36),
  act(114, 'act_like', 'Лайк', 'thumbs-up', 36),
  act(115, 'act_dislike', 'Дизлайк', 'thumbs-down', 36),
  act(116, 'act_watched', 'Просмотрено / Прослушано', 'check', 36),
  act(117, 'act_resume', 'Продолжить с позиции', 'play', 36),
  act(118, 'act_readd', 'Передобавить в MatriX', 'plus', 36),
  act(119, 'act_versions', 'Все версии', 'layers', 36),
  act(120, 'act_find_better', 'Найти 4K / FLAC', 'search', 36),
  act(121, 'act_trailer', 'Трейлер', 'film', 36),
  act(122, 'act_queue_add', 'В очередь', 'list-plus', 38),
  act(123, 'act_play_next', 'Играть следующим', 'chevron-right', 36),
  act(124, 'act_move_queue', 'Переместить в очереди', 'arrow-up-down', 38),
  act(125, 'act_add_playlist', 'В плейлист', 'bookmark', 38),
  act(126, 'act_pick_files', 'Выбор файлов / серий', 'check-square', 36),
  act(127, 'act_edit_tags', 'Править теги / имя', 'edit', 36),
  act(128, 'act_lyrics', 'Текст песни', 'file-text', 36),
  act(129, 'act_replaygain', 'ReplayGain / Нормализация', 'sliders', 36),
  act(130, 'act_priority', 'Приоритет', 'zap', 36),
  act(131, 'act_recheck', 'Проверить хэш', 'refresh', 38),
  act(132, 'act_copy_hash', 'Копировать Infohash', 'copy', 36),
  act(133, 'act_export_m3u', 'Экспорт m3u', 'file-text', 40),
  act(134, 'act_drop_ram', 'Сбросить кэш RAM', 'bolt', 40),
  act(135, 'act_refresh', 'Обновить инфо', 'refresh', 38),
  act(136, 'act_stop', 'Остановить задачу', 'square', 36),
  act(137, 'act_remove_list', 'Убрать из списка / плейлиста', 'minus', 36),
  act(138, 'act_delete_disk', 'Удалить из MatriX / с диска', 'trash', 36),
  act(139, 'act_more', 'Меню всех действий', 'more', 34),
];

export const MASTER_COLUMN_CATALOG: ColumnSpec[] = [
  ...GENERAL_COLUMNS,
  ...VIDEO_COLUMNS,
  ...AUDIO_COLUMNS,
  ...TORRENT_P2P_COLUMNS,
  ...ACTION_COLUMNS,
];

export const COLUMN_SPEC_MAP: Map<string, ColumnSpec> = new Map(
  MASTER_COLUMN_CATALOG.map((c) => [c.id, c])
);

export function findColumnSpec(id: string): ColumnSpec | undefined {
  return COLUMN_SPEC_MAP.get(id);
}
