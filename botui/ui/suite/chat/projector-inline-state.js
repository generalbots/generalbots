    let projectorState = {
        isOpen: false, contentType: null, source: null, options: {},
        currentSlide: 1, totalSlides: 1, currentImage: 0, totalImages: 1,
        zoom: 100, rotation: 0, isPlaying: false, isLooping: false, isMuted: false,
        lineNumbers: true, wordWrap: false
    };

    function projectorIcon(name, size) {
        return window.GBIcons ? window.GBIcons.html(name, size || 16) : "";
    }

    function setProjectorIcon(id, name, size) {
        const el = document.getElementById(id);
        if (el) el.innerHTML = projectorIcon(name, size);
    }

    function getMediaElement() {
        return document.querySelector('.projector-video, .projector-audio');
    }

    function openProjector(data) {
        const overlay = document.getElementById('projector-overlay');
        const loading = document.getElementById('projector-loading');
        const title = document.getElementById('projector-title');
        const icon = document.getElementById('projector-icon');
        projectorState = { ...projectorState, isOpen: true, contentType: data.content_type,
            source: data.source_url, options: data.options || {} };
        title.textContent = data.title || 'Content Viewer';
        const icons = { 'Video': 'film', 'Audio': 'music', 'Image': 'image', 'Pdf': 'file',
            'Presentation': 'layout', 'Code': 'terminal', 'Spreadsheet': 'chart', 'Markdown': 'note',
            'Html': 'globe', 'Document': 'file' };
        icon.innerHTML = projectorIcon(icons[data.content_type] || 'folder', 20);
        loading.classList.remove('hidden');
        hideAllControls();
        overlay.classList.remove('hidden');
        if (window.GBInputMode) {
            window.GBInputMode.enter({
                name: 'projector',
                labelKey: 'input-mode-destination-projector',
                labelFallback: 'Content viewer',
                destination: window.gbT ? window.gbT('projector-input-destination', 'the content viewer')
                    : 'the content viewer',
                keyboard: true,
                escape: true,
                fullscreenElement: document.querySelector('.projector-container'),
                exitOnFullscreenLoss: false,
                exitLabelKey: 'action-close',
                exitFallback: 'Close',
                onExit: closeProjector
            });
        }
        loadContent(data);
    }

    function loadContent(data) {
        const content = document.getElementById('projector-content');
        const loading = document.getElementById('projector-loading');
        setTimeout(() => {
            loading.classList.add('hidden');
            switch (data.content_type) {
                case 'Video': loadVideo(content, data); break;
                case 'Audio': loadAudio(content, data); break;
                case 'Image': loadImage(content, data); break;
                case 'Pdf': loadPdf(content, data); break;
                case 'Presentation': loadPresentation(content, data); break;
                case 'Code': loadCode(content, data); break;
                case 'Markdown': loadMarkdown(content, data); break;
                case 'Iframe':
                case 'Html': loadIframe(content, data); break;
                default: loadGeneric(content, data);
            }
        }, 300);
    }

    function loadVideo(container, data) {
        const loading = document.getElementById('projector-loading');
        const video = document.createElement('video');
        video.className = 'projector-video';
        video.src = data.source_url;
        video.controls = false;
        video.autoplay = data.options?.autoplay || false;
        video.loop = data.options?.loop_content || false;
        video.muted = data.options?.muted || false;
        video.addEventListener('loadedmetadata', () => {
            loading.classList.add('hidden');
            updateTimeDisplay();
        });
        video.addEventListener('timeupdate', () => { updateProgress(); updateTimeDisplay(); });
        video.addEventListener('play', () => {
            projectorState.isPlaying = true;
            setProjectorIcon('play-pause-btn', 'pause');
        });
        video.addEventListener('pause', () => {
            projectorState.isPlaying = false;
            setProjectorIcon('play-pause-btn', 'play');
        });
        video.addEventListener('ended', () => {
            if (!projectorState.isLooping) {
                projectorState.isPlaying = false;
                setProjectorIcon('play-pause-btn', 'play');
            }
        });
        clearContent(container);
        container.appendChild(video);
        showControls('media');
    }

    function loadAudio(container, data) {
        const wrapper = document.createElement('div');
        wrapper.style.textAlign = 'center';
        wrapper.style.padding = '40px';
        const visualizer = document.createElement('canvas');
        visualizer.className = 'audio-visualizer';
        visualizer.id = 'audio-visualizer';
        wrapper.appendChild(visualizer);
        const audio = document.createElement('audio');
        audio.className = 'projector-audio';
        audio.src = data.source_url;
        audio.autoplay = data.options?.autoplay || false;
        audio.loop = data.options?.loop_content || false;
        audio.addEventListener('loadedmetadata', () => updateTimeDisplay());
        audio.addEventListener('timeupdate', () => { updateProgress(); updateTimeDisplay(); });
        audio.addEventListener('play', () => {
            projectorState.isPlaying = true;
            setProjectorIcon('play-pause-btn', 'pause');
        });
        audio.addEventListener('pause', () => {
            projectorState.isPlaying = false;
            setProjectorIcon('play-pause-btn', 'play');
        });
        wrapper.appendChild(audio);
        clearContent(container);
        container.appendChild(wrapper);
        showControls('media');
    }

    function loadImage(container, data) {
        const img = document.createElement('img');
        img.className = 'projector-image';
        img.src = data.source_url;
        img.alt = data.title || 'Image';
        img.id = 'projector-img';
        img.addEventListener('load', () => {
            document.getElementById('projector-loading').classList.add('hidden');
        });
        img.addEventListener('error', () => {
            showError(gbT("chat-failed-to-load-image", "Failed to load image"));
        });
        clearContent(container);
        container.appendChild(img);
        document.getElementById('prev-image-btn').style.display =
            projectorState.totalImages > 1 ? 'block' : 'none';
        document.getElementById('next-image-btn').style.display =
            projectorState.totalImages > 1 ? 'block' : 'none';
        showControls('image');
        updateImageInfo();
    }

    function loadPdf(container, data) {
        const iframe = document.createElement('iframe');
        iframe.className = 'projector-pdf';
        iframe.src = `/static/pdfjs/web/viewer.html?file=${encodeURIComponent(data.source_url)}`;
        clearContent(container);
        container.appendChild(iframe);
        showControls('slide');
    }

    function loadPresentation(container, data) {
        const wrapper = document.createElement('div');
        wrapper.className = 'projector-presentation';
        const slideContainer = document.createElement('div');
        slideContainer.className = 'slide-container';
        slideContainer.id = 'slide-container';
        const slideImg = document.createElement('img');  
        slideImg.className = 'slide-content';
        slideImg.id = 'slide-content';
        slideImg.src = `${data.source_url}?slide=1`;
        slideContainer.appendChild(slideImg);
        wrapper.appendChild(slideContainer);
        clearContent(container);
        container.appendChild(wrapper);
        showControls('slide');
        updateSlideInfo();
    }

    function loadCode(container, data) {
        const wrapper = document.createElement('div');
        wrapper.className = 'projector-code';
        wrapper.id = 'code-container';
        if (projectorState.lineNumbers) { wrapper.classList.add('line-numbers'); }
        const pre = document.createElement('pre');
        const code = document.createElement('code');
        fetch(data.source_url)
            .then(res => res.text())
            .then(text => {
                const lines = text.split('\n').map(line =>
                    `<span class="line">${escapeHtml(line)}</span>`
                ).join('\n');
                code.innerHTML = lines;
                if (window.Prism) { Prism.highlightElement(code); }
            })
            .catch(() => {
                code.textContent = gbT("chat-failed-to-load-code", "Failed to load code");
            });
        pre.appendChild(code);
        wrapper.appendChild(pre);
        clearContent(container);
        container.appendChild(wrapper);
        const filename = data.source_url.split('/').pop();
        document.getElementById('code-info').textContent = filename;
        showControls('code');
    }

    function loadMarkdown(container, data) {
        const wrapper = document.createElement('div');
        wrapper.className = 'projector-markdown';
        fetch(data.source_url)
            .then(res => res.text())
            .then(text => {
                const parsed = parseMarkdown(text);
                wrapper.innerHTML =
                    window.GBSanitize && typeof window.GBSanitize.html === 'function'
                        ? window.GBSanitize.html(parsed)
                        : escapeHtml(text);
            })
            .catch(() => {
                wrapper.innerHTML = '<p data-i18n="chat-str-failed-to-load-markdown"></p>';
            });
        clearContent(container);
        container.appendChild(wrapper);
        hideAllControls();
    }

    function loadIframe(container, data) {
        const iframe = document.createElement('iframe');
        iframe.className = 'projector-iframe';
        iframe.src = data.source_url;
        iframe.allow = 'accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture';
        iframe.allowFullscreen = true;
        clearContent(container);
        container.appendChild(iframe);
        hideAllControls();
    }

    function loadGeneric(container, data) {
        const wrapper = document.createElement('div');
        wrapper.style.textAlign = 'center';
        wrapper.style.padding = '40px';
        wrapper.style.color = 'var(--text-muted, var(--id-muted))';
        wrapper.innerHTML = `
        <div class="projector-generic-icon" aria-hidden="true">${window.GBIcons ? window.GBIcons.html("folder", 56) : ""}</div>
        <div style="font-size: var(--id-text-lg); margin-bottom: 10px;">Cannot preview this file type</div>
        <a href="${data.source_url}" download style="color: var(--id-accent-text); text-decoration: none;">
            <span data-icon="download"></span> Download File
        </a>
    `;
        clearContent(container);
        container.appendChild(wrapper);
        hideAllControls();
    }

    function showError(message) {
        const content = document.getElementById('projector-content');
        content.innerHTML = `
        <div class="projector-error">
            <span class="projector-error-icon" aria-hidden="true">${(window.GBIcons ? window.GBIcons.html("alert", 20) : "")}</span>
            <span class="projector-error-message">${message}</span>
        </div>
    `;
    }

    function clearContent(container) {
        const loading = document.getElementById('projector-loading');
        container.innerHTML = '';
        container.appendChild(loading);
    }

    function showControls(type) {
        hideAllControls();
        const controls = document.getElementById(`${type}-controls`);
        if (controls) { controls.classList.remove('hidden'); }
    }

    function hideAllControls() {
        document.getElementById('media-controls').classList.add('hidden');
        document.getElementById('slide-controls').classList.add('hidden');
        document.getElementById('image-controls').classList.add('hidden');
        document.getElementById('code-controls').classList.add('hidden');
    }

    function closeProjector() {
        const overlay = document.getElementById('projector-overlay');
        overlay.classList.add('hidden');
        projectorState.isOpen = false;
        const media = getMediaElement();
        if (media) { media.pause(); media.src = ''; }
        const content = document.getElementById('projector-content');
        const loading = document.getElementById('projector-loading');
        content.innerHTML = '';
        content.appendChild(loading);
    }

    function closeProjectorOnOverlay(event) {
        if (event.target.id === 'projector-overlay') { closeProjector(); }
    }

    function togglePlayPause() {
        const media = getMediaElement();
        if (media) {
            if (media.paused) { media.play(); } else { media.pause(); }
        }
    }

    function mediaSeekBack() {
        const media = getMediaElement();
        if (media) { media.currentTime = Math.max(0, media.currentTime - 10); }
    }

    function mediaSeekForward() {
        const media = getMediaElement();
        if (media) { media.currentTime = Math.min(media.duration, media.currentTime + 10); }
    }
