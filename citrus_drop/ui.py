"""PySide6 화면. 변환 로직은 converters/pdf_tools/jobs에 있습니다."""
from datetime import datetime
import math
import os
from pathlib import Path

from PySide6.QtCore import Qt, Signal, Slot, QPointF, QRectF, QSize
from PySide6.QtGui import QColor, QCursor, QFont, QGuiApplication, QIcon, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import (QCheckBox, QComboBox, QDialog, QDialogButtonBox, QFileDialog, QFrame, QHBoxLayout, QLabel,
                               QListWidget, QListWidgetItem, QMainWindow, QProgressBar, QPushButton,
                               QPlainTextEdit, QScrollArea, QStyle, QStyleOptionButton, QVBoxLayout, QWidget)

from . import __version__
from .models import available_operations, normalize_files
from .storage import Settings, bundled_directory
from .theme import COLORS, FONT_BODY, FONT_SMALL, FONT_STRONG, FONT_SUBHEADING, STYLESHEET


def local_files(event) -> list[Path]:
    if not event.possibleActions() & Qt.DropAction.CopyAction:
        return []
    urls = event.mimeData().urls() if event.mimeData().hasUrls() else []
    try:
        return normalize_files(url.toLocalFile() for url in urls if url.isLocalFile())
    except (OSError, ValueError):
        return []


def make_button(text, callback, role=None, name=None) -> QPushButton:
    """클릭으로는 포커스를 받지 않아 포커스 테두리가 키보드 사용 중에만 보입니다."""
    button = QPushButton(text)
    button.setFocusPolicy(Qt.FocusPolicy.TabFocus)
    if role:
        button.setProperty("role", role)
    if name:
        button.setObjectName(name)
    button.clicked.connect(callback)
    return button


def make_label(text, role="muted") -> QLabel:
    label = QLabel(text)
    label.setWordWrap(True)
    label.setProperty("role", role)
    return label


def draw_stroke(widget, color, points):
    painter = QPainter(widget)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setPen(QPen(QColor(COLORS[color]), 2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
    painter.drawPolyline(points)
    painter.end()


class FormatBox(QComboBox):
    """화면 배율과 관계없이 선명하도록 화살표를 직접 그립니다."""

    def paintEvent(self, event):
        super().paintEvent(event)
        x, y = self.width() - 20, self.height() / 2
        draw_stroke(self, "muted" if self.isEnabled() else "disabled",
                    [QPointF(x - 4, y - 2), QPointF(x, y + 2), QPointF(x + 4, y - 2)])

    def wheelEvent(self, event):
        # 화면을 스크롤하다가 출력 형식이 바뀌지 않게 합니다.
        event.ignore()


class CheckBox(QCheckBox):
    def paintEvent(self, event):
        super().paintEvent(event)
        if not self.isChecked():
            return
        option = QStyleOptionButton()
        self.initStyleOption(option)
        center = QRectF(self.style().subElementRect(QStyle.SubElement.SE_CheckBoxIndicator, option, self)).center()
        draw_stroke(self, "on_citrus" if self.isEnabled() else "disabled",
                    [center + QPointF(-4, 0), center + QPointF(-1, 3), center + QPointF(4, -3)])


class HintList(QListWidget):
    """비어 있을 때 안내 문구를 표시하고, 긴 이름은 가운데를 줄입니다."""

    def __init__(self, hint, name):
        super().__init__()
        self.hint = hint
        self.setAccessibleName(name)
        self.setTextElideMode(Qt.TextElideMode.ElideMiddle)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)

    def paintEvent(self, event):
        super().paintEvent(event)
        if self.count():
            return
        painter = QPainter(self.viewport())
        painter.setPen(QColor(COLORS["muted"]))
        painter.drawText(self.viewport().rect().adjusted(8, 0, -8, 0),
                         Qt.AlignmentFlag.AlignCenter | Qt.TextFlag.TextWordWrap, self.hint)
        painter.end()


class DropArea(QFrame):
    files_dropped = Signal(list)

    def __init__(self):
        super().__init__()
        self.setAcceptDrops(True)
        self.setProperty("active", False)
        self.row = QHBoxLayout(self)
        self.row.setContentsMargins(24, 24, 24, 24)
        self.row.setSpacing(16)
        words = QVBoxLayout()
        words.setSpacing(4)
        words.addWidget(make_label("여기에 파일을 놓으세요", "subheading"))
        words.addWidget(make_label("이미지, PDF, 영상, 음성을 변환하고 다른 파일은 ZIP으로 묶습니다."))
        self.row.addLayout(words, 1)

    def set_active(self, active):
        if self.property("active") != active:
            self.setProperty("active", active)
            self.style().unpolish(self)
            self.style().polish(self)

    def dragEnterEvent(self, event):
        accepted = bool(local_files(event))
        self.set_active(accepted)
        if accepted:
            event.setDropAction(Qt.DropAction.CopyAction)
            event.accept()
        else:
            event.ignore()

    def dragMoveEvent(self, event):
        self.dragEnterEvent(event)

    def dragLeaveEvent(self, event):
        self.set_active(False)
        event.accept()

    def dropEvent(self, event):
        self.set_active(False)
        files = local_files(event)
        if files:
            self.files_dropped.emit(files)
            event.setDropAction(Qt.DropAction.CopyAction)
            event.accept()
        else:
            event.ignore()


class MainWindow(QMainWindow):
    requested = Signal(list, str)
    cancel_requested = Signal()
    close_requested = Signal()
    quit_requested = Signal()

    def __init__(self, settings: Settings):
        super().__init__()
        self.settings = settings
        self.files: list[Path] = []
        self.busy = False
        self.allow_close = False
        self.setWindowTitle("Citrus Drop")
        # 배율이 높은 노트북에서도 창이 작업 표시줄 밖으로 나가지 않게 합니다.
        available = QGuiApplication.primaryScreen().availableGeometry()
        self.setMinimumSize(650, 560)
        self.resize(760, max(560, min(840, available.height() - 48)))
        self.setStyleSheet(STYLESHEET)
        central = QWidget()
        self.setCentralWidget(central)
        outer_layout = QVBoxLayout(central)
        outer_layout.setContentsMargins(0, 0, 0, 0)
        outer_layout.setSpacing(0)
        outer_layout.addLayout(self._build_header())
        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        scroll.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        scroll.setWidget(self._build_body())
        outer_layout.addWidget(scroll, 1)
        outer_layout.addWidget(self._build_footer())
        self.refresh_files()
        self.refresh_ffmpeg()

    def _build_header(self):
        header = QHBoxLayout()
        header.setContentsMargins(32, 16, 20, 12)
        header.setSpacing(4)
        logo = QIcon(str(bundled_directory() / "assets" / "logo.png")).pixmap(QSize(28, 28), self.devicePixelRatioF())
        if not logo.isNull():
            mark = QLabel()
            mark.setPixmap(logo)
            header.addWidget(mark)
            header.addSpacing(4)
        header.addWidget(make_label("Citrus Drop", "brand"), 1)
        self.about_button = make_button("앱 정보", self.show_about, "quiet")
        self.about_button.setToolTip("버전, 제작 정보 및 라이선스를 확인합니다.")
        header.addWidget(self.about_button)
        self.close_button = make_button("창 닫기", self.close, "quiet")
        self.close_button.setToolTip("창을 닫습니다. 트레이를 사용할 수 있으면 백그라운드에서 계속 실행합니다.")
        header.addWidget(self.close_button)
        self.quit_button = make_button("프로그램 종료", self.quit_requested.emit, "quiet", "quit")
        self.quit_button.setToolTip("앱을 완전히 종료합니다. 진행 중인 작업이 있으면 취소 여부를 확인합니다.")
        header.addWidget(self.quit_button)
        return header

    def _build_body(self):
        body = QWidget()
        layout = QVBoxLayout(body)
        layout.setContentsMargins(32, 12, 32, 24)
        layout.setSpacing(8)
        layout.addWidget(make_label("파일을 놓으면, 변환됩니다.", "heading"))
        layout.addWidget(make_label("탐색기에서 파일을 끌다가 Shift를 누르고, 원형 메뉴의 형식 위에 놓으세요."))
        self.gesture_checkbox = CheckBox("Shift 원형 메뉴 사용")
        self.gesture_checkbox.setFocusPolicy(Qt.FocusPolicy.TabFocus)
        self.gesture_checkbox.setChecked(True)
        layout.addWidget(self.gesture_checkbox, 0, Qt.AlignmentFlag.AlignLeft)
        layout.addSpacing(12)
        self.drop_area = DropArea()
        self.drop_area.files_dropped.connect(self.add_files)
        self.drop_area.row.addWidget(make_button("파일 추가", self.pick_files))
        layout.addWidget(self.drop_area)

        self.file_section = QWidget()
        files = QVBoxLayout(self.file_section)
        files.setContentsMargins(0, 8, 0, 0)
        files.setSpacing(8)
        toolbar = QHBoxLayout()
        toolbar.setSpacing(4)
        self.file_count = make_label("", "section")
        toolbar.addWidget(self.file_count, 1)
        self.up_button = make_button("위로", lambda: self.move_selected(-1), "quiet")
        self.down_button = make_button("아래로", lambda: self.move_selected(1), "quiet")
        for button in (self.up_button, self.down_button, make_button("비우기", self.clear_files, "quiet")):
            toolbar.addWidget(button)
        files.addLayout(toolbar)
        self.file_list = HintList("", "변환할 파일 목록")
        self.file_list.setFixedHeight(120)
        self.file_list.currentRowChanged.connect(self.refresh_order_buttons)
        files.addWidget(self.file_list)
        layout.addWidget(self.file_section)

        layout.addSpacing(16)
        format_label = make_label("출력 형식", "section")
        layout.addWidget(format_label)
        self.formats = FormatBox()
        self.formats.setPlaceholderText("파일을 추가하면 고를 수 있습니다")
        self.formats.setAccessibleName("출력 형식")
        format_label.setBuddy(self.formats)
        layout.addWidget(self.formats)
        layout.addWidget(make_label("결과는 원본과 같은 폴더에 저장합니다. 이름이 겹치면 번호를 붙입니다."))
        self.image_hint = make_label("PDF는 목록 순서대로 A4 페이지에 배치합니다. GIF와 TIFF는 첫 프레임만 사용합니다.", "small")
        layout.addWidget(self.image_hint)

        layout.addSpacing(16)
        layout.addWidget(make_label("작업 기록", "section"))
        self.history = HintList("변환을 마치면 결과 파일의 위치가 여기에 표시됩니다.", "작업 기록")
        self.history.setMinimumHeight(104)
        layout.addWidget(self.history, 1)

        settings_row = QHBoxLayout()
        settings_row.setContentsMargins(0, 8, 0, 0)
        self.ffmpeg_status = make_label("")
        settings_row.addWidget(self.ffmpeg_status, 1)
        settings_row.addWidget(make_button("FFmpeg 선택", self.pick_ffmpeg))
        layout.addLayout(settings_row)
        self.close_hint = make_label("창을 닫아도 트레이에서 계속 실행합니다. 완전히 끝내려면 프로그램 종료를 누르세요.", "small")
        layout.addWidget(self.close_hint)
        return body

    def _build_footer(self):
        """실행 버튼과 진행 상태는 스크롤 위치와 관계없이 항상 보입니다."""
        footer = QFrame()
        footer.setObjectName("footer")
        layout = QVBoxLayout(footer)
        layout.setContentsMargins(32, 12, 32, 16)
        layout.setSpacing(12)
        self.status = make_label("준비되었습니다. 파일은 서버로 업로드되지 않습니다.")
        layout.addWidget(self.status)
        self.progress = QProgressBar()
        self.progress.setAccessibleName("변환 진행 상태")
        self.progress.setRange(0, 1)
        self.progress.setValue(0)
        self.progress.setTextVisible(False)
        self.progress.setFixedHeight(4)
        layout.addWidget(self.progress)
        actions = QHBoxLayout()
        actions.setSpacing(8)
        self.run_button = make_button("변환 실행", self.submit, name="run")
        actions.addWidget(self.run_button, 1)
        self.cancel_button = make_button("취소", self.cancel_requested.emit, name="cancel")
        self.cancel_button.setEnabled(False)
        actions.addWidget(self.cancel_button)
        layout.addLayout(actions)
        return footer

    def show_about(self):
        dialog = QDialog(self)
        dialog.setObjectName("about_dialog")
        dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        dialog.setWindowTitle("Citrus Drop 앱 정보")
        dialog.setWindowModality(Qt.WindowModality.WindowModal)
        dialog.resize(720, 600)
        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(24, 20, 24, 20)
        layout.setSpacing(12)
        layout.addWidget(make_label(f"Citrus Drop {__version__}", "subheading"))
        notices = QPlainTextEdit()
        notices.setReadOnly(True)
        parts = []
        for name in ("LICENSE", "AUTHORS.md", "THIRD_PARTY_NOTICES.md", "assets/fonts/OFL.txt"):
            try:
                content = (bundled_directory() / name).read_text(encoding="utf-8")
            except OSError:
                content = "문서를 읽을 수 없습니다. 공식 저장소의 라이선스 안내를 확인해 주세요."
            parts.append(f"[{name}]\n\n{content}")
        notices.setPlainText("\n\n".join(parts))
        layout.addWidget(notices)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Close)
        buttons.button(QDialogButtonBox.StandardButton.Close).setText("닫기")
        buttons.rejected.connect(dialog.close)
        layout.addWidget(buttons)
        dialog.show()

    def add_files(self, files):
        try:
            self.files = normalize_files(self.files + list(files))
            self.refresh_files()
        except (OSError, ValueError) as error:
            self.status.setText(f"파일 목록을 읽지 못했습니다: {error}")

    def pick_files(self):
        files, _ = QFileDialog.getOpenFileNames(self, "변환할 파일 선택", "", "모든 파일 (*)")
        self.add_files(files)

    def clear_files(self):
        self.files.clear()
        self.refresh_files()

    def move_selected(self, direction):
        index = self.file_list.currentRow()
        destination = index + direction
        if index < 0 or not 0 <= destination < len(self.files):
            return
        self.files.insert(destination, self.files.pop(index))
        self.refresh_files()
        self.file_list.setCurrentRow(destination)

    def refresh_files(self):
        previous = self.formats.currentData()
        self.file_list.clear()
        for path in self.files:
            item = QListWidgetItem(path.name)
            item.setToolTip(str(path))
            self.file_list.addItem(item)
        self.file_count.setText(f"파일 {len(self.files)}개")
        self.file_section.setVisible(bool(self.files))
        self.formats.clear()
        for operation in available_operations(self.files, self.settings.ffmpeg() is not None):
            self.formats.addItem(f"{operation.label}  ·  {operation.description}", operation.id)
        selected = self.formats.findData(previous)
        self.formats.setCurrentIndex(max(selected, 0) if self.formats.count() else -1)
        self.formats.setEnabled(self.formats.count() > 0)
        self.image_hint.setVisible(self.formats.findData("pdf") >= 0)
        self.refresh_order_buttons()
        self.run_button.setEnabled(bool(self.files) and not self.busy)

    def refresh_order_buttons(self, _row=None):
        index = self.file_list.currentRow()
        self.up_button.setEnabled(index > 0)
        self.down_button.setEnabled(0 <= index < len(self.files) - 1)

    def submit(self):
        operation_id = self.formats.currentData()
        if self.files and operation_id:
            self.requested.emit(list(self.files), operation_id)

    def pick_ffmpeg(self):
        filter_text = "FFmpeg (ffmpeg.exe)" if os.name == "nt" else "모든 파일 (*)"
        filename, _ = QFileDialog.getOpenFileName(self, "사용할 FFmpeg 실행 파일 선택", "", filter_text)
        if not filename:
            return
        try:
            self.settings.save_ffmpeg(Path(filename))
            self.refresh_ffmpeg()
            self.refresh_files()
        except OSError as error:
            self.status.setText(f"설정을 저장하지 못했습니다: {error}")

    def refresh_ffmpeg(self):
        executable = self.settings.ffmpeg()
        self.ffmpeg_status.setText("FFmpeg가 연결되어 영상과 음성도 변환할 수 있습니다." if executable else "영상과 음성을 변환하려면 FFmpeg를 연결하세요.")
        self.ffmpeg_status.setToolTip(str(executable or ""))

    def set_busy(self, busy):
        self.busy = busy
        self.cancel_button.setEnabled(busy)
        self.run_button.setEnabled(bool(self.files) and not busy)
        self.run_button.setText("변환 중" if busy else "변환 실행")
        self.progress.setRange(0, 0 if busy else 1)
        if not busy:
            self.progress.setValue(0)

    @Slot(str, bool)
    def add_history(self, message, failed=False):
        item = QListWidgetItem(datetime.now().strftime("%H:%M:%S") + ("  실패  " if failed else "  ") + message)
        item.setToolTip(message)
        if failed:
            item.setForeground(QColor(COLORS["danger"]))
        self.history.insertItem(0, item)
        if self.history.count() > 100:
            self.history.takeItem(100)

    def reveal(self):
        self.showNormal()
        self.raise_()
        self.activateWindow()

    def closeEvent(self, event):
        if self.allow_close:
            event.accept()
        else:
            event.ignore()
            self.close_requested.emit()


class WheelWindow(QWidget):
    requested = Signal(list, str)
    center = 190
    inner = 72
    outer = 174
    gap = 0.018
    corner = 8

    def __init__(self, settings: Settings):
        flags = Qt.WindowType.Tool | Qt.WindowType.FramelessWindowHint | Qt.WindowType.WindowStaysOnTopHint | Qt.WindowType.WindowDoesNotAcceptFocus
        super().__init__(None, flags)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
        self.setAcceptDrops(True)
        self.setFixedSize(380, 420)
        self.settings = settings
        self.files = []
        self.operations = []
        self.hover = -1
        self.hint = "파일을 이동해 주세요"

    def open_at_cursor(self):
        self.files, self.operations, self.hover = [], [], -1
        self.hint = "파일을 메뉴 안으로 이동해 주세요"
        position = QCursor.pos()
        screen = self.screen() if self.isVisible() else None
        screen = QGuiApplication.screenAt(position) or screen or QGuiApplication.primaryScreen()
        rect = screen.availableGeometry()
        x = max(rect.left(), min(position.x() - self.center, rect.right() + 1 - self.width()))
        y = max(rect.top(), min(position.y() - self.center, rect.bottom() + 1 - self.height()))
        self.move(x, y)
        self.show()
        self.update()

    def hit(self, position: QPointF) -> int:
        if not self.operations:
            return -1
        x, y = position.x() - self.center, position.y() - self.center
        if not self.inner <= math.hypot(x, y) <= self.outer:
            return -1
        step = math.tau / len(self.operations)
        angle = (math.atan2(y, x) + math.pi / 2 + step / 2) % math.tau
        index = int(angle / step)
        within = angle - index * step
        return -1 if within < self.gap or within > step - self.gap else index

    def _read_drag(self, event):
        files = local_files(event)
        if files != self.files:
            self.files = files
            self.operations = available_operations(files, self.settings.ffmpeg() is not None)
        self.hover = self.hit(event.position())
        if not files:
            self.hint = "이 PC에 저장된 파일만 변환할 수 있습니다"
        elif self.hover >= 0:
            self.hint = "마우스를 놓으면 실행합니다"
        else:
            self.hint = "원하는 형식 위로 이동하세요"
        self.update()
        return bool(files)

    def dragEnterEvent(self, event):
        if self._read_drag(event):
            event.setDropAction(Qt.DropAction.CopyAction)
            event.accept()
        else:
            event.ignore()

    def dragMoveEvent(self, event):
        if self._read_drag(event) and self.hover >= 0:
            event.setDropAction(Qt.DropAction.CopyAction)
            event.accept()
        else:
            event.ignore()

    def dragLeaveEvent(self, event):
        self.hover = -1
        self.update()
        event.accept()

    def dropEvent(self, event):
        if self._read_drag(event) and self.hover >= 0:
            operation_id = self.operations[self.hover].id
            files = list(self.files)
            event.setDropAction(Qt.DropAction.CopyAction)
            event.accept()
            self.hide()
            self.requested.emit(files, operation_id)
        else:
            event.ignore()
            self.hide()

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        # 투명 창은 이전 프레임을 명시적으로 지워야 안내 글자가 겹치지 않습니다.
        painter.setCompositionMode(QPainter.CompositionMode.CompositionMode_Source)
        painter.fillRect(self.rect(), QColor(0, 0, 0, 1))
        painter.setCompositionMode(QPainter.CompositionMode.CompositionMode_SourceOver)
        # 로고의 감귤 단면처럼 껍질 테두리 안에 모서리가 둥근 과육 조각을 둡니다.
        middle = QPointF(self.center, self.center)
        painter.setPen(QPen(QColor(COLORS["citrus"]), 3))
        painter.setBrush(QColor(COLORS["ground"]))
        painter.drawEllipse(middle, self.outer + 6, self.outer + 6)
        if self.operations:
            step = math.tau / len(self.operations)
            for index, operation in enumerate(self.operations):
                angle = -math.pi / 2 + index * step
                active = index == self.hover
                color = QColor(COLORS["citrus" if active else "raised"])
                painter.setPen(QPen(color, self.corner * 2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
                painter.setBrush(color)
                painter.drawPath(self._segment(angle, step))
                x, y = self.center + 124 * math.cos(angle), self.center + 124 * math.sin(angle)
                self._text(painter, operation.label, x, y, FONT_BODY, "on_citrus" if active else "text", True)
        if self.hover >= 0:
            operation = self.operations[self.hover]
            self._text(painter, operation.label, self.center, self.center - 16, FONT_SUBHEADING, "citrus", True)
            self._text(painter, operation.description, self.center, self.center + 16, FONT_SMALL, "text", width=112, height=36)
        elif self.files:
            self._text(painter, f"파일 {len(self.files)}개", self.center, self.center, FONT_STRONG, "text", True)
        else:
            self._text(painter, "여기로 끌어오세요", self.center, self.center, FONT_BODY, "text", True)
        painter.setPen(Qt.PenStyle.NoPen)
        painter.setBrush(QColor(COLORS["ground"]))
        painter.drawRoundedRect(QRectF(50, 384, 280, 32), 16, 16)
        self._text(painter, self.hint, self.center, 400, FONT_SMALL, "text", width=264)

    def _segment(self, angle, step) -> QPainterPath:
        """둥근 외곽선의 두께만큼 안쪽으로 줄인 조각 경로입니다."""
        path = QPainterPath()
        for radius, direction in ((self.outer - self.corner, 1), (self.inner + self.corner, -1)):
            half = step / 2 - (self.corner + 2) / radius
            for j in range(41):
                point_angle = angle + direction * (-half + 2 * half * j / 40)
                point = QPointF(self.center + radius * math.cos(point_angle), self.center + radius * math.sin(point_angle))
                path.lineTo(point) if path.elementCount() else path.moveTo(point)
        path.closeSubpath()
        return path

    @staticmethod
    def _text(painter, text, x, y, size, color, bold=False, width=112, height=32):
        painter.setPen(QColor(COLORS[color]))
        font = QFont(painter.font())
        font.setPixelSize(size)
        font.setWeight(QFont.Weight.DemiBold if bold else QFont.Weight.Normal)
        painter.setFont(font)
        painter.drawText(QRectF(x - width / 2, y - height / 2, width, height),
                         Qt.AlignmentFlag.AlignCenter | Qt.TextFlag.TextWordWrap, text)
