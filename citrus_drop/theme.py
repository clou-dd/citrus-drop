"""색·글자 크기 토큰과 공통 스타일시트. 화면 코드에는 색상값을 직접 쓰지 않습니다."""
from string import Template

# 로고의 남색 바탕과 감귤색에서 가져온 색입니다.
COLORS = {
    "ground": "#0D1626",
    "surface": "#14213A",
    "raised": "#20314F",
    "raised_hover": "#2C4166",
    "raised_press": "#192741",
    "line": "#5F779F",
    "text": "#F2F5FA",
    "muted": "#AEBCD2",
    "disabled": "#8292AD",
    "citrus": "#FFAA5C",
    "citrus_hover": "#FFBE82",
    "citrus_press": "#EE9542",
    "on_citrus": "#171D26",
    "drop_active": "#33302F",
    "danger": "#FF9B95",
    "danger_hover": "#6B2F39",
    "danger_press": "#54232C",
}

# 글자 크기(px): 보조 설명 · 본문 · 강조 · 소제목 · 제목
FONT_SMALL, FONT_BODY, FONT_STRONG, FONT_SUBHEADING, FONT_HEADING = 12, 14, 16, 18, 28

# 여백과 크기는 4px 단위입니다. 포커스 테두리는 항상 2px을 차지해 배치가 움직이지 않습니다.
STYLESHEET = Template("""
QWidget { background: $ground; color: $text; font-size: ${body}px; }
QLabel { background: transparent; }
QLabel[role="muted"] { color: $muted; }
QLabel[role="small"] { color: $muted; font-size: ${small}px; }
QLabel[role="section"] { font-size: ${strong}px; font-weight: 600; }
QLabel[role="brand"] { font-size: ${strong}px; font-weight: 700; }
QLabel[role="heading"] { font-size: ${heading}px; font-weight: 700; }
QLabel[role="subheading"] { font-size: ${subheading}px; font-weight: 600; }

QPushButton { background: $raised; border: 2px solid $raised; border-radius: 8px; padding: 6px 12px; }
QPushButton:hover { background: $raised_hover; border-color: $raised_hover; }
QPushButton:pressed { background: $raised_press; border-color: $raised_press; }
QPushButton:disabled { background: $surface; border-color: $surface; color: $disabled; }
QPushButton:focus { border-color: $citrus; }
QPushButton[role="quiet"] { background: transparent; border-color: transparent; color: $muted; }
QPushButton[role="quiet"]:hover { background: $raised; color: $text; }
QPushButton[role="quiet"]:pressed { background: $raised_press; }
QPushButton[role="quiet"]:focus { border-color: $citrus; color: $text; }
QPushButton#quit:hover { background: $danger_hover; color: $text; }
QPushButton#quit:pressed { background: $danger_press; }
QPushButton#run { background: $citrus; border-color: $citrus; color: $on_citrus; font-weight: 700; font-size: ${strong}px; padding: 10px 12px; }
QPushButton#run:hover { background: $citrus_hover; border-color: $citrus_hover; }
QPushButton#run:pressed { background: $citrus_press; border-color: $citrus_press; }
QPushButton#run:focus { border-color: $text; }
QPushButton#run:disabled { background: $raised; border-color: $raised; color: $disabled; }
QPushButton#cancel { padding: 10px 20px; }

DropArea { background: $surface; border: 2px dashed $line; border-radius: 16px; }
DropArea[active="true"] { background: $drop_active; border: 2px solid $citrus; }

QListWidget, QPlainTextEdit { background: $surface; border: 2px solid $surface; border-radius: 8px; padding: 4px; }
QListWidget:focus, QPlainTextEdit:focus { border-color: $citrus; }
QListWidget::item { padding: 6px 8px; border-radius: 4px; }
QListWidget::item:hover { background: $raised; }
QListWidget::item:selected { background: $raised_hover; color: $text; }

QComboBox { background: $raised; border: 2px solid $raised; border-radius: 8px; padding: 8px 36px 8px 12px; }
QComboBox:hover { background: $raised_hover; border-color: $raised_hover; }
QComboBox:focus, QComboBox:on { border-color: $citrus; }
QComboBox:disabled { background: $surface; border-color: $surface; color: $disabled; }
QComboBox::drop-down { border: none; width: 36px; }
QComboBox::down-arrow { image: none; }
QComboBox QAbstractItemView { background: $raised; border: 2px solid $raised_hover; padding: 4px; outline: none; selection-background-color: $raised_hover; selection-color: $text; }
QComboBox QAbstractItemView::item { min-height: 32px; }

QCheckBox { spacing: 8px; padding: 4px; border: 2px solid transparent; border-radius: 8px; }
QCheckBox:focus { border-color: $citrus; }
QCheckBox:disabled { color: $disabled; }
QCheckBox::indicator { width: 16px; height: 16px; border: 2px solid $line; border-radius: 4px; background: $surface; }
QCheckBox::indicator:hover { border-color: $citrus; }
QCheckBox::indicator:checked { background: $citrus; border-color: $citrus; }
QCheckBox::indicator:disabled { background: $surface; border-color: $raised; }

QProgressBar { background: $raised; border: none; border-radius: 2px; }
QProgressBar::chunk { background: $citrus; border-radius: 2px; }

QScrollArea { border: none; }
QScrollBar:vertical { background: transparent; width: 12px; margin: 0; }
QScrollBar::handle:vertical { background: $raised_hover; border-radius: 4px; min-height: 32px; margin: 2px; }
QScrollBar::handle:vertical:hover { background: $line; }
QScrollBar::add-line, QScrollBar::sub-line { width: 0; height: 0; }
QScrollBar::add-page, QScrollBar::sub-page { background: transparent; }

QFrame#footer, QFrame#footer QLabel { background: $surface; }
QToolTip { background: $raised; color: $text; border: 1px solid $line; padding: 4px; }
QMenu { background: $raised; padding: 4px; }
QMenu::item { padding: 8px 20px; border-radius: 4px; }
QMenu::item:selected { background: $raised_hover; }
""").substitute(COLORS, small=FONT_SMALL, body=FONT_BODY, strong=FONT_STRONG,
                subheading=FONT_SUBHEADING, heading=FONT_HEADING)
