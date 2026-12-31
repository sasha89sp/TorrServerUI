import React from 'react';
import {
  Activity,
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  ArrowUpDown,
  Bell,
  Bolt,
  Bookmark,
  Calendar,
  Camera,
  Check,
  CheckSquare,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Clock,
  Copy,
  Database,
  Disc,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FileText,
  Film,
  Filter,
  Flame,
  Folder,
  Globe,
  GripVertical,
  HardDrive,
  Hash,
  Heart,
  Info,
  Layers,
  LayoutPanelLeft,
  Link2,
  ListMusic,
  ListPlus,
  Lock,
  Mic,
  Minus,
  Monitor,
  Moon,
  MoreVertical,
  Music,
  Palette,
  Pause,
  Pencil,
  Pin,
  Play,
  Plus,
  Radio,
  RefreshCw,
  Repeat,
  RotateCcw,
  Search,
  Send,
  Settings,
  Share2,
  Shield,
  Shuffle,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  Square,
  Star,
  Sun,
  Table2,
  ThumbsDown,
  ThumbsUp,
  Timer,
  Trash2,
  Tv,
  Unlock,
  Users,
  Volume2,
  VolumeX,
  X,
  Zap,
} from 'lucide-react';

interface ArgusIconProps {
  name: string;
  size?: number;
  className?: string;
}

export const ArgusIcon: React.FC<ArgusIconProps> = ({ name, size = 15, className }) => {
  const props = { size, strokeWidth: 1.7, className, style: { flexShrink: 0 } };
  switch (name) {
    case 'search': return <Search {...props} />;
    case 'bolt': return <Bolt {...props} />;
    case 'download': return <Download {...props} />;
    case 'music': return <Music {...props} />;
    case 'clock': return <Clock {...props} />;
    case 'layout': return <LayoutPanelLeft {...props} />;
    case 'settings':
    case 'gear': return <Settings {...props} />;
    case 'globe': return <Globe {...props} />;
    case 'grip': return <GripVertical {...props} />;
    case 'monitor': return <Monitor {...props} />;
    case 'sparkles': return <Sparkles {...props} />;
    case 'database': return <Database {...props} />;
    case 'shield': return <Shield {...props} />;
    case 'hard-drive': return <HardDrive {...props} />;
    case 'folder': return <Folder {...props} />;
    case 'users': return <Users {...props} />;
    case 'activity': return <Activity {...props} />;
    case 'info': return <Info {...props} />;
    case 'play': return <Play {...props} />;
    case 'pause': return <Pause {...props} />;
    case 'square': return <Square {...props} />;
    case 'tv': return <Tv {...props} />;
    case 'star': return <Star {...props} />;
    case 'heart': return <Heart {...props} />;
    case 'link': return <Link2 {...props} />;
    case 'more': return <MoreVertical {...props} />;
    case 'table': return <Table2 {...props} />;
    case 'sliders': return <SlidersHorizontal {...props} />;
    case 'refresh': return <RefreshCw {...props} />;
    case 'lock': return <Lock {...props} />;
    case 'unlock': return <Unlock {...props} />;
    case 'eye': return <Eye {...props} />;
    case 'eye-off': return <EyeOff {...props} />;
    case 'trash': return <Trash2 {...props} />;
    case 'x': return <X {...props} />;
    case 'arrow-up': return <ArrowUp {...props} />;
    case 'arrow-down': return <ArrowDown {...props} />;
    case 'arrow-up-down': return <ArrowUpDown {...props} />;
    case 'bookmark': return <Bookmark {...props} />;
    case 'check': return <Check {...props} />;
    case 'check-square': return <CheckSquare {...props} />;
    case 'chevron-down': return <ChevronDown {...props} />;
    case 'chevron-left': return <ChevronLeft {...props} />;
    case 'chevron-right': return <ChevronRight {...props} />;
    case 'chevron-up': return <ChevronUp {...props} />;
    case 'rotate-ccw': return <RotateCcw {...props} />;
    case 'copy': return <Copy {...props} />;
    case 'edit': return <Pencil {...props} />;
    case 'external': return <ExternalLink {...props} />;
    case 'file-text': return <FileText {...props} />;
    case 'film': return <Film {...props} />;
    case 'filter': return <Filter {...props} />;
    case 'flame': return <Flame {...props} />;
    case 'calendar': return <Calendar {...props} />;
    case 'hash': return <Hash {...props} />;
    case 'layers': return <Layers {...props} />;
    case 'list-plus': return <ListPlus {...props} />;
    case 'mic': return <Mic {...props} />;
    case 'minus': return <Minus {...props} />;
    case 'pin': return <Pin {...props} />;
    case 'plus': return <Plus {...props} />;
    case 'send': return <Send {...props} />;
    case 'share': return <Share2 {...props} />;
    case 'thumbs-down': return <ThumbsDown {...props} />;
    case 'thumbs-up': return <ThumbsUp {...props} />;
    case 'skip-back': return <SkipBack {...props} />;
    case 'skip-forward': return <SkipForward {...props} />;
    case 'volume': return <Volume2 {...props} />;
    case 'volume-x': return <VolumeX {...props} />;
    case 'zap': return <Zap {...props} />;
    case 'radio': return <Radio {...props} />;
    case 'disc': return <Disc {...props} />;
    case 'list-music': return <ListMusic {...props} />;
    case 'repeat': return <Repeat {...props} />;
    case 'shuffle': return <Shuffle {...props} />;
    case 'timer': return <Timer {...props} />;
    case 'bell': return <Bell {...props} />;
    case 'camera': return <Camera {...props} />;
    case 'sun': return <Sun {...props} />;
    case 'moon': return <Moon {...props} />;
    case 'palette': return <Palette {...props} />;
    case 'libreget': return <ArrowDownToLine {...props} />;
    default: return <Info {...props} />;
  }
};
