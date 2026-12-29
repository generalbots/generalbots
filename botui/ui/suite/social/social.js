
    (function () {
        "use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("social");

        var newPostReturnFocus = null;
        var contentLoadSequence = 0;
        var contentLoadByNode = new WeakMap();
        var trendingLoadRevision = 0;

        function beginContentLoad(content) {
            var sequence = ++contentLoadSequence;
            contentLoadByNode.set(content, sequence);
            return sequence;
        }

        function ownsContentLoad(content, sequence) {
            return !!content && content.isConnected && contentLoadByNode.get(content) === sequence;
        }

        function showNewPostModal() {
            var active = document.activeElement;
            newPostReturnFocus = active && active !== document.body && active !== document.documentElement &&
                active.closest && !active.closest("#newPostModal") ? active : null;
            document.getElementById("newPostModal").classList.add("active");
            document.querySelector(".post-textarea").focus();
        }

        function closeNewPostModal() {
            document.getElementById("newPostModal").classList.remove("active");
            var form = document.getElementById("newPostForm");
            form.reset();
            form.querySelector("#postAttachments").replaceChildren();
            form.querySelector(".post-limit").hidden = true;
            var target = newPostReturnFocus;
            newPostReturnFocus = null;
            if (target && document.contains(target) && typeof target.focus === "function") {
                target.focus();
            }
        }

        function handlePostCreated(event) {
            if (event.detail.successful) {
                closeNewPostModal();
                (socialHost || document).querySelector('.social-tab[data-tab="feed"]').click();
                if (window.GBAlerts) {
                    window.GBAlerts.info(
                        "Social",
                        "Post created successfully!",
                    );
                }
            }
        }

        function togglePollCreator() {
            var attachments = document.getElementById("postAttachments");
            var existing = attachments.querySelector(".poll-creator");
            if (existing) {
                existing.remove();
                return;
            }
            var pollHtml =
                '<div class="poll-creator">' +
                '<input type="text" name="poll_question" placeholder="Ask a question..." class="poll-question" />' +
                '<div class="poll-options">' +
                '<input type="text" name="poll_option_1" placeholder="Option 1" />' +
                '<input type="text" name="poll_option_2" placeholder="Option 2" />' +
                '<button type="button" class="btn-add-option" onclick="addPollOption()">+ Add option</button>' +
                "</div>" +
                "</div>";
            attachments.insertAdjacentHTML("beforeend", pollHtml);
        }

        function addPollOption() {
            var options = document.querySelector(".poll-options");
            var count = options.querySelectorAll("input").length + 1;
            var input = document.createElement("input");
            input.type = "text";
            input.name = "poll_option_" + count;
            input.placeholder = "Option " + count;
            options.insertBefore(
                input,
                options.querySelector(".btn-add-option"),
            );
        }

        var socialHost = document.currentScript && document.currentScript.closest('[id^="window-body-"]');
        // The modal endpoint stores text immediately, without media, polls or a queue.
        var postForm = (socialHost || document).querySelector("#newPostForm");
        if (postForm) {
            postForm.addEventListener("htmx:beforeRequest", function (event) {
                if (event.target !== this) return;
                var date = this.elements.namedItem("scheduled_at");
                var unsupported = date.value || date.validity.badInput ||
                    this.querySelector("#postAttachments .attachment-chip, #postAttachments .poll-creator");
                var notice = this.querySelector(".post-limit");
                if (!unsupported) {
                    notice.hidden = true;
                    return;
                }
                event.preventDefault();
                notice.hidden = false;
                notice.focus();
            });
        }

        function contentFor(trigger) {
            var owner = trigger && trigger.closest ? trigger.closest("[data-gb-app=social]") : null;
            return (owner || socialHost || document).querySelector("#social-content");
        }
        function socialStateMessage(key, fallback) {
            var message = document.createElement('p');
            message.setAttribute('role', 'status');
            message.setAttribute('aria-live', 'polite');
            message.textContent = typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
            var state = document.createElement('div');
            state.className = 'empty-feed';
            state.appendChild(message);
            return state;
        }
        (socialHost || document).querySelectorAll(".social-tab").forEach(function (tab) {
            tab.addEventListener("click", function () {
                (socialHost || document).querySelectorAll(".social-tab").forEach(function (t) {
                    t.classList.remove("active");
                });
                this.classList.add("active");
            });
        });

        window.showNewPostModal = showNewPostModal;
        window.closeNewPostModal = closeNewPostModal;
        window.handlePostCreated = handlePostCreated;
        window.togglePollCreator = togglePollCreator;
        window.addPollOption = addPollOption;

        window.showFeed = function(shouldApply, trigger, community) {
            var content = contentFor(trigger);
            if (!content) return;
            var request = beginContentLoad(content);
            var guarded = typeof shouldApply === "function";
            var isCurrent = function () {
                return ownsContentLoad(content, request) && !content.querySelector("[data-analytics-view]") &&
                    (!guarded || shouldApply());
            };
            var results = content;
            var url = '/api/social/feed';
            if (community) {
                url += '?community_id=' + encodeURIComponent(community.id);
                var heading = document.createElement('h3');
                heading.textContent = community.name;
                heading.tabIndex = -1;
                results = document.createElement('div');
                content.replaceChildren(heading, results);
                heading.focus();
            }
            results.replaceChildren(socialStateMessage('social-feed-loading', 'Loading feed…'));
            fetch(url, { credentials: 'same-origin' }).then(function(response){
                if (!response.ok) {
                    var error = new Error('feed_unavailable');
                    error.status = response.status;
                    throw error;
                }
                return response.json();
            }).then(function(d){
                if (!isCurrent()) return;
                if (!d || !Array.isArray(d.posts)) throw new Error('invalid_feed_response');
                if (!d.posts.length) {
                    results.replaceChildren(socialStateMessage('social-feed-empty', 'No posts yet. Be the first to share something!'));
                    return;
                }
                d.posts.forEach(function(p) {
                    if (!p || typeof p.content !== 'string' || (community && p.community_id !== community.id)) {
                        throw new Error('invalid_feed_post');
                    }
                });
                if (!window.GBSocialInteractions) {
                    results.innerHTML = d.posts.map(function (post) {
                        return '<article class="post-card"><div class="post-content">' + escapeHtml(post.content) + '</div></article>';
                    }).join("");
                    return;
                }
                results.replaceChildren(...d.posts.map(window.GBSocialInteractions.postCard));
            }).catch(function(error){
                if (!isCurrent()) return;
                var denied = error && (error.status === 401 || error.status === 403);
                results.replaceChildren(socialStateMessage(
                    denied ? 'social-feed-denied' : 'social-feed-failed',
                    denied ? 'You do not have permission to view this feed.' : 'Could not load feed. Try again.'
                ));
            });
        };

        window.showCommunities = function(trigger) {
            var content = contentFor(trigger);
            if (!content) return;
            var request = beginContentLoad(content);
            var isCurrent = function () {
                return ownsContentLoad(content, request) && !content.querySelector("[data-analytics-view]");
            };
            content.replaceChildren(socialStateMessage('social-communities-loading', 'Loading communities…'));
            fetch('/api/social/communities', { credentials: 'same-origin' }).then(function(response){
                if (!response.ok) {
                    var error = new Error('communities_unavailable');
                    error.status = response.status;
                    throw error;
                }
                return response.json();
            }).then(function(d){
                if (!isCurrent()) return;
                if (!Array.isArray(d)) throw new Error('invalid_communities_response');
                if (!d.length) {
                    content.replaceChildren(socialStateMessage('social-communities-empty', 'No communities yet.'));
                    return;
                }
                var cards = document.createDocumentFragment();
                d.forEach(function(c) {
                    if (!c || typeof c.id !== 'string' || !c.id.trim() || typeof c.name !== 'string' || !c.name.trim()) {
                        throw new Error('invalid_community');
                    }
                    var card = document.createElement('div');
                    card.className = 'social-post post-card';
                    var open = document.createElement('button');
                    open.type = 'button';
                    open.textContent = c.name;
                    open.addEventListener('click', function() {
                        if (isCurrent()) window.showFeed(null, open, c);
                    });
                    var description = document.createElement('div');
                    description.className = 'post-body';
                    description.textContent = c.description || '';
                    card.append(open, description);
                    if (window.GBSocialInteractions) window.GBSocialInteractions.membership(card, c, function () {
                        refreshMemberships();
                        if (isCurrent()) window.showCommunities(content);
                    });
                    cards.appendChild(card);
                });
                content.replaceChildren(cards);
            }).catch(function(error){
                if (!isCurrent()) return;
                var denied = error && (error.status === 401 || error.status === 403);
                content.replaceChildren(socialStateMessage(
                    denied ? 'social-communities-denied' : 'social-communities-failed',
                    denied ? 'You do not have permission to view communities.' : 'Could not load communities. Try again.'
                ));
            });
        };

        window.showAnnouncements = function(trigger) {
            var content = contentFor(trigger);
            if (!content) return;
            var request = beginContentLoad(content);
            var isCurrent = function () {
                return ownsContentLoad(content, request) && !content.querySelector("[data-analytics-view]");
            };
            function stateMessage(key, fallback) {
                var message = document.createElement('p');
                message.setAttribute('role', 'status');
                message.setAttribute('aria-live', 'polite');
                message.textContent = typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
                var state = document.createElement('div');
                state.className = 'empty-feed';
                state.appendChild(message);
                return state;
            }
            content.replaceChildren(stateMessage('social-announcements-loading', 'Loading announcements…'));
            fetch('/api/social/announcements').then(function(response){
                if (!response.ok) throw Object.assign(new Error('announcements_unavailable'), { status: response.status });
                return response.json();
            }).then(function(posts){
                if (!isCurrent()) return;
                if (!Array.isArray(posts)) throw new Error('invalid_announcements_response');
                if (!posts.length) {
                    content.replaceChildren(stateMessage('social-announcements-empty', 'No announcements yet.'));
                    return;
                }
                content.innerHTML = posts.map(function(p) {
                    if (!p || typeof p.content !== 'string') throw new Error('invalid_announcement');
                    var authorName = p.author && (p.author.name || p.author.display_name);
                    var author = authorName ? '<strong>' + escapeHtml(authorName) + '</strong> ' : '';
                    var label = window.gbT ? window.gbT('social-announcements', 'Announcements') : 'Announcements';
                    return '<div class="social-post announcement"><div class="post-header">' + author + '<span class="badge-announcement">' + escapeHtml(label) + '</span></div><div class="post-body">' + escapeHtml(p.content) + '</div></div>';
                }).join('');
            }).catch(function(error){
                if (!isCurrent()) return;
                if (error && (error.status === 401 || error.status === 403)) {
                    content.replaceChildren(stateMessage('error-permission-denied', "You don't have permission to perform this action."));
                    return;
                }
                content.replaceChildren(stateMessage('social-announcements-failed', 'Could not load announcements. Try again.'));
            });
        };

        function escapeHtml(text) {
            var div = document.createElement('div');
            div.textContent = text == null ? '' : String(text);
            return div.innerHTML;
        }

        function escapeAttr(text) {
            return escapeHtml(text)
                .replace(/"/g, '&quot;')
                .replace(/'/g, '&#39;');
        }

        window.__socialXssSelfTest = function () {
            var payload = '<img src=x onerror="alert(1)">';
            var escaped = escapeHtml(payload);
            if (escaped.indexOf('<') !== -1 || escaped.indexOf('>') !== -1) return false;
            var probe = document.createElement('div');
            probe.innerHTML = escaped;
            return probe.querySelector('img') === null && probe.textContent === payload;
        };

        function populateSidebars() {
            loadMyCommunities();
            loadTrending();
            loadSuggestedCommunities();
            loadRecentActivity();
            loadPeopleSuggestions();
        }

        function refreshMemberships() {
            loadMyCommunities();
            loadSuggestedCommunities();
            if (window.__socialInline) window.__socialInline.refresh();
        }

        var suggestedRevision = 0;
        function loadMyCommunities() {
            var el = document.getElementById("my-communities");
            if (!el) return;
            var revision = el.socialRevision = (el.socialRevision || 0) + 1;
            fetch('/api/social/my-communities').then(function(r){
                if (!r.ok) throw new Error('communities ' + r.status);
                return r.json();
            }).then(function(list){
                if (revision !== el.socialRevision) return;
                if (!Array.isArray(list)) throw new Error('invalid communities response');
                if (!list.length) {
                    var empty = window.gbT ? window.gbT('social-no-community', 'No Community') : 'No Community';
                    el.innerHTML = '<p class="empty-state" role="status" data-i18n="social-no-community">' + escapeHtml(empty) + '</p>';
                    return;
                }
                el.replaceChildren();
                list.forEach(function (c) {
                    var open = document.createElement("button");
                    open.type = "button";
                    open.className = "community-item";
                    open.dataset.communityId = c.id;
                    open.textContent = c.name + " (" + c.member_count + ")";
                    open.addEventListener("click", function () {
                        window.showFeed(null, open, c);
                    });
                    el.append(open);
                });
            }).catch(function(){
                if (revision !== el.socialRevision) return;
                var message = window.gbT ? window.gbT('gb-state-error-title', 'Could not load this content') : 'Could not load this content';
                el.innerHTML = '<p class="empty-state" role="status" data-i18n="gb-state-error-title">' + escapeHtml(message) + '</p>';
            });
        }

        function loadTrending() {
            var el = document.getElementById('trending-topics');
            if (!el) return;
            var revision = ++trendingLoadRevision;
            fetch('/api/social/trending').then(function(r){return r.json()}).then(function(list){
                if (revision !== trendingLoadRevision) return;
                if (!list || !list.length) { el.innerHTML = '<p class="empty-state">No trending topics</p>'; return; }
                el.innerHTML = list.map(function(t){
                    return '<div class="trending-item" data-tag="' + escapeAttr(t.tag) + '">#' + escapeHtml(t.tag) + ' <span class="trending-count">' + escapeHtml(t.count) + '</span></div>';
                }).join('');
                if (!el.__trendingBound) {
                    el.__trendingBound = true;
                    el.addEventListener('click', function (event) {
                        var item = event.target.closest && event.target.closest('.trending-item');
                        if (!item || !el.contains(item)) return;
                        applyTrending(encodeURIComponent(item.getAttribute('data-tag') || ''));
                    });
                }
            }).catch(function(){
                if (revision !== trendingLoadRevision) return;
                el.innerHTML = '<p class="empty-state">Could not load</p>';
            });
        }

        function applyTrending(tag) {
            var ta = document.querySelector('.post-textarea');
            if (ta) { showNewPostModal(); ta.value = ta.value + ' #' + decodeURIComponent(tag); }
        }

        function loadSuggestedCommunities() {
            var revision = ++suggestedRevision;
            var el = (socialHost || document).querySelector('#suggested-communities');
            if (!el) return;
            fetch('/api/ui/social/suggested').then(function(r){
                return requireSocialSuccess(r, "suggestions").text();
            }).then(function(html){
                if (revision !== suggestedRevision) return;
                el.innerHTML = html;
                el.querySelectorAll("[data-join-community]").forEach(function (button) {
                    window.GBSocialInteractions.membership(button.parentElement, {
                        id: button.dataset.joinCommunity, join_policy: "open"
                    }, function () {
                        refreshMemberships();
                        var tab = (socialHost || document).querySelector(".social-tab.active");
                        if (tab && tab.dataset.tab === "communities") window.showCommunities(tab);
                        if (tab && tab.dataset.tab === "feed") window.showFeed(null, tab);
                    }, button);
                });
            }).catch(function(){
                if (revision === suggestedRevision) el.replaceChildren(socialStateMessage("gb-state-error-title", "Could not load this content"));
            });
        }

        function loadRecentActivity() {
            var el = document.getElementById('recent-activity');
            if (!el) return;
            fetch('/api/social/activity').then(function(r){return r.json()}).then(function(list){
                if (!list || !list.length) { el.innerHTML = '<p class="empty-state">No recent activity</p>'; return; }
                el.innerHTML = list.map(function(a){
                    var when = a.created_at ? gbFormatDateTime(new Date(a.created_at)) : '';
                    return '<div class="activity-item"><span class="activity-kind">' + escapeHtml(a.kind) + '</span><span class="activity-summary">' + escapeHtml(a.summary) + '</span><span class="activity-time">' + escapeHtml(when) + '</span></div>';
                }).join('');
            }).catch(function(){ el.innerHTML = '<p class="empty-state">Could not load</p>'; });
        }

        var peopleHost = socialHost;
        var peopleRevision = 0;
        function loadPeopleSuggestions() {
            var el = (peopleHost || document).querySelector('#people-suggestions');
            if (!el) return;
            var revision = ++peopleRevision;
            var noteId = "peopleFollowUnavailable" + (peopleHost ? "-" + peopleHost.id : "");
            var reason = window.gbT ? window.gbT("social-follow-unavailable",
                "Following is not available yet. No follow request was sent.") :
                "Following is not available yet. No follow request was sent.";
            fetch('/api/social/people').then(function(r){
                if (!r.ok) throw new Error('people ' + r.status);
                return r.json();
            }).then(function(list){
                if (!el.isConnected || revision !== peopleRevision) return;
                if (!list || !list.length) {
                    el.innerHTML = '<p class="empty-state" data-i18n="social-people-empty">No suggestions</p>';
                    return;
                }
                var note = '<p class="person-follow-note" id="' + escapeAttr(noteId) + '" role="note" '
                    + 'data-i18n="social-follow-unavailable">' + escapeHtml(reason) + '</p>';
                el.innerHTML = list.map(function(p){
                    return '<div class="person-item">'
                        + '<span class="person-name">' + escapeHtml(p.name) + '</span>'
                        + '<button type="button" class="btn-follow" disabled '
                        + 'aria-describedby="' + escapeAttr(noteId) + '" '
                        + 'data-i18n-title="social-follow-unavailable" '
                        + 'title="' + escapeAttr(reason) + '">'
                        + '<span data-i18n="social-follow">Follow</span></button>'
                        + '</div>';
                }).join('') + note;
            }).catch(function(){
                if (!el.isConnected || revision !== peopleRevision) return;
                var message = window.gbT ? window.gbT("gb-state-error-title", "Could not load this content") : "Could not load this content";
                el.innerHTML = '<p class="empty-state" role="status" data-i18n="gb-state-error-title">' + escapeHtml(message) + '</p>';
            });
        }

        // No person-follow endpoint is mounted. Keep this global neutral so any
        // inline handler retained by a previously loaded view cannot write praise.
        function followPerson() {
            return false;
        }

        function addPostImage() {
            var input = document.createElement('input');
            input.type = 'file';
            input.accept = 'image/*';
            input.multiple = true;
            input.onchange = function(e) {
                var files = e.target.files;
                var box = document.getElementById('postAttachments');
                if (!box || !files) return;
                Array.prototype.forEach.call(files, function(f) {
                    var chip = document.createElement('div');
                    chip.className = 'attachment-chip';
                    chip.innerHTML = '<span>' + escapeHtml(f.name) + '</span><button type="button" onclick="this.parentElement.remove()">×</button>';
                    box.appendChild(chip);
                });
            };
            input.click();
        }

        function schedulePost() {
            var sched = document.querySelector('.schedule-input');
            if (sched) {
                sched.scrollIntoView({ behavior: 'smooth', block: 'center' });
                sched.focus();
                var notice = sched.form.querySelector(".post-limit");
                if (notice) notice.hidden = false;
                else if (window.GBAlerts) window.GBAlerts.info('Social', 'Pick a date and time to schedule your post');
            }
        }

        window.applyTrending = applyTrending;
        window.followPerson = followPerson;
        window.addPostImage = addPostImage;
        window.schedulePost = schedulePost;
        window.populateSidebars = populateSidebars;

        function requireSocialSuccess(response, action) {
            if (!response || !response.ok) {
                throw new Error(action + " failed (HTTP " + (response ? response.status : "unknown") + ")");
            }
            return response;
        }

        window.likePost = function(postId) {
            fetch('/api/social/posts/' + postId + '/react', {
                method: 'POST',
                headers: {'Content-Type': 'application/json'},
                body: JSON.stringify({reaction_type: 'like'})
            }).then(function(response){
                return requireSocialSuccess(response, "Like");
            }).then(function(){
                htmx.trigger('#social-content', 'refresh');
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "likePost")
                                    : console.error("likePost", fetchError);
              });
        };

        window.commentPost = function(postId) {
            var input = document.getElementById('comment-input-' + postId);
            if (!input || !input.value.trim()) return;
            fetch('/api/social/posts/' + postId + '/comments', {
                method: 'POST',
                headers: {'Content-Type':'application/json'},
                body: JSON.stringify({content: input.value.trim()})
            }).then(function(response){
                return requireSocialSuccess(response, "Comment");
            }).then(function(){
                input.value = '';
                htmx.trigger('#social-content', 'refresh');
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "commentPost")
                                    : console.error("commentPost", fetchError);
              });
        };

        window.sharePost = function(postId) {
            fetch('/api/social/posts/' + postId + '/react', {
                method: 'POST',
                headers: {'Content-Type': 'application/json'},
                body: JSON.stringify({reaction_type: 'share'})
            }).then(function(response){
                return requireSocialSuccess(response, "Share");
            }).then(function(){
                if (window.GBAlerts) window.GBAlerts.info('Social', 'Post shared!');
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "sharePost")
                                    : console.error("sharePost", fetchError);
              });
        };

        window.deletePost = async function(postId) {
            const confirmed = await new Promise(function(resolve) {
                if (window.GBModal && typeof window.GBModal.confirm === 'function') {
                    try {
                        window.GBModal.confirm('Delete this post?', 'Confirm', function() { resolve(true); }, function() { resolve(false); });
                        return;
                    } catch (e) {
                        console.error('GBModal.confirm failed', e);
                    }
                }
                resolve(false);
            });
            if (!confirmed) return;
            fetch('/api/social/posts/' + postId, {method:'DELETE'}).then(function(){
                htmx.trigger('#social-content', 'refresh');
            })
              .catch(function (fetchError) {
                window.gbLogError ? gbLogError(fetchError, "sharePost")
                                    : console.error("if", fetchError);
              });
        };
    })();

(function () {
  "use strict";
  var host = document.getElementById("socialInlineComposer");
  if (window.GBSocialInline && host) window.__socialInline = window.GBSocialInline.mount(host);
})();


(function () {
  "use strict";
  var host = document.currentScript && document.currentScript.closest('[id^="window-body-"]');
  var activeTab = (host || document).querySelector('.social-tab.active');
  if (activeTab && activeTab.dataset.tab === "feed") window.showFeed(null, activeTab);
  if (activeTab && typeof window.populateSidebars === "function") window.populateSidebars();
})();
