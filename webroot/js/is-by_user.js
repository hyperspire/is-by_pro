
document.addEventListener('DOMContentLoaded', (event) => {
  attachEventListeners();
});

function attachEventListeners() {
  stopDMPolling();

  const listeners = [
    attachUsernameHoverCardEventListener,
    attachAcknowledgePostEventListener,
    attachCopyLinkEventListener,
    attachPinPostEventListener,
    attachDeletePostEventListener,
    attachNewPostEventListener,
    attachSelectUserEventListener,
    attachSelectPostEventListener,
    attachProHomeEventListener,
    attachEditPostEventListener,
    attachShowEditProEventListener,
    attachEditProEventListener,
    attachDirectMessageEventListeners,
    attachPostsInfiniteScrollEventListener,
    attachFollowersInfiniteScrollEventListener,
    attachDMContactsInfiniteScrollEventListener,
    attachDMContactSearchEventListener,
    attachSSEListener,
    attachGlobalPushInitializer,
    attachRichPreviewsEventListener,
    attachE2EEKeyInitializer,
  ];

  listeners.forEach((setup) => {
    try {
      setup();
    } catch (error) {
      console.error('Listener setup failed:', setup.name, error);
    }
  });
}

function attachUsernameHoverCardEventListener() {
  const profileLinks = Array.from(document.querySelectorAll('a[href*="/v1/profile/"]'));
  if (profileLinks.length === 0) {
    return;
  }

  let hoverCard = document.getElementById('user-hover-card');
  if (!hoverCard) {
    hoverCard = document.createElement('div');
    hoverCard.id = 'user-hover-card';
    hoverCard.style.display = 'none';
    document.body.appendChild(hoverCard);
  }

  let showTimer = null;
  let hideTimer = null;

  const clearTimers = () => {
    if (showTimer) {
      window.clearTimeout(showTimer);
      showTimer = null;
    }
    if (hideTimer) {
      window.clearTimeout(hideTimer);
      hideTimer = null;
    }
  };

  const hideCard = () => {
    hoverCard.style.display = 'none';
  };

  const scheduleHide = () => {
    if (hideTimer) {
      window.clearTimeout(hideTimer);
    }
    hideTimer = window.setTimeout(() => {
      hideCard();
    }, 180);
  };

  hoverCard.addEventListener('mouseenter', () => {
    if (hideTimer) {
      window.clearTimeout(hideTimer);
      hideTimer = null;
    }
  });

  hoverCard.addEventListener('mouseleave', () => {
    scheduleHide();
  });

  profileLinks.forEach((link) => {
    if (link.dataset.hoverCardBound === '1') {
      return;
    }

    const username = extractProfileUsernameFromHref(link.getAttribute('href'));
    if (!username) {
      return;
    }

    link.dataset.hoverCardBound = '1';
    link.dataset.hoverUsername = username;

    const showForLink = () => {
      clearTimers();
      showTimer = window.setTimeout(async () => {
        await showUsernameHoverCard(link, username, hoverCard);
      }, 180);
    };

    link.addEventListener('mouseenter', showForLink);
    link.addEventListener('focus', showForLink);
    link.addEventListener('mouseleave', scheduleHide);
    link.addEventListener('blur', scheduleHide);
  });
}

function extractProfileUsernameFromHref(href) {
  if (!href) {
    return '';
  }

  try {
    const parsed = new URL(href, window.location.origin);
    const segments = parsed.pathname.split('/').filter(Boolean);
    if (segments.length < 3) {
      return '';
    }
    if (segments[0] !== 'v1' || segments[1] !== 'profile') {
      return '';
    }
    return decodeURIComponent(segments[2] || '').trim();
  } catch (error) {
    return '';
  }
}

function positionHoverCard(anchor, hoverCard) {
  const rect = anchor.getBoundingClientRect();
  const cardWidth = hoverCard.offsetWidth || 260;
  const cardHeight = hoverCard.offsetHeight || 140;

  let left = window.scrollX + rect.left;
  let top = window.scrollY + rect.bottom + 8;

  const maxLeft = window.scrollX + window.innerWidth - cardWidth - 10;
  if (left > maxLeft) {
    left = Math.max(window.scrollX + 10, maxLeft);
  }

  const maxTop = window.scrollY + window.innerHeight - cardHeight - 10;
  if (top > maxTop) {
    top = Math.max(window.scrollY + 10, window.scrollY + rect.top - cardHeight - 8);
  }

  hoverCard.style.left = `${left}px`;
  hoverCard.style.top = `${top}px`;
}

async function showUsernameHoverCard(anchor, username, hoverCard) {
  hoverCard.innerHTML = '<p><em>Loading...</em></p>';
  hoverCard.style.display = 'block';
  positionHoverCard(anchor, hoverCard);

  try {
    const response = await fetch(`/v1/user/hover/${encodeURIComponent(username)}`, {
      method: 'GET',
      headers: {
        'Accept': 'application/json',
      },
    });

    if (!response.ok) {
      hoverCard.innerHTML = '<p><em>Unavailable</em></p>';
      positionHoverCard(anchor, hoverCard);
      return;
    }

    const data = await response.json();
    if (data.success !== true) {
      hoverCard.innerHTML = '<p><em>Unavailable</em></p>';
      positionHoverCard(anchor, hoverCard);
      return;
    }

    let actionsHTML = '';
    if (data.show_follow === true) {
      actionsHTML += `
        <form class="user-hover-action-form" action="/v1/follow" method="POST">
          <input type="hidden" name="target_user" value="${escapeHTML(data.username)}">
          <input class="user-hover-action user-hover-follow" type="submit" value="Follow">
        </form>`;
    }

    if (data.show_unfollow === true) {
      actionsHTML += `
        <form class="user-hover-action-form" action="/v1/unfollow" method="POST">
          <input type="hidden" name="target_user" value="${escapeHTML(data.username)}">
          <input class="user-hover-action user-hover-unfollow" type="submit" value="Unfollow">
        </form>`;
    }

    if (actionsHTML === '' && data.logged_in !== true) {
      actionsHTML = '<p class="user-hover-muted"><em>Login to follow users.</em></p>';
    }

    const rankIcon = data.rank_icon ? escapeHTML(data.rank_icon) : '/images/ranks/pvt.svg';

    hoverCard.innerHTML = `
      <p class="user-hover-title"><img class="user-hover-rank-icon" src="${rankIcon}" alt="Rank" width="14" height="14">@${escapeHTML(data.username)}</p>
      <p class="user-hover-rank">Rank ${escapeHTML(data.rank_level)}: ${escapeHTML(data.rank_name)}</p>
      <p class="user-hover-acks">Unique ACKs: ${escapeHTML(data.unique_acknowledgments)}</p>
      <div class="user-hover-actions">${actionsHTML}</div>`;
    positionHoverCard(anchor, hoverCard);
  } catch (error) {
    hoverCard.innerHTML = '<p><em>Unavailable</em></p>';
    positionHoverCard(anchor, hoverCard);
  }
}

function getCurrentIBUID() {
  const selectUserForm = document.getElementById('select-user-form');
  const ibUIDField = selectUserForm?.querySelector('input[name="ib_uid"]');
  return ibUIDField ? Number(ibUIDField.value) : NaN;
}

function stopDMPolling() {
  if (window.dmUnreadInterval) {
    window.clearInterval(window.dmUnreadInterval);
    window.dmUnreadInterval = null;
  }

  if (window.dmThreadInterval) {
    window.clearInterval(window.dmThreadInterval);
    window.dmThreadInterval = null;
  }
}

function attachDirectMessageEventListeners() {
  const dmPanel = document.getElementById('dm-panel');
  const dmForm = document.getElementById('dm-form');
  const dmThread = document.getElementById('dm-thread');
  const dmStatus = document.getElementById('dm-message-status');
  const dmTargetLabel = document.getElementById('dm-target-user');
  const dmTargetInput = document.getElementById('dm-target-user-input');
  const dmUnreadCount = document.getElementById('dm-unread-count');
  const dmInboxLinks = document.querySelectorAll('.dm-inbox-display');
  const dmButtons = document.querySelectorAll('.open-dm');

  const inviteForms = document.querySelectorAll('.invite-reinforcement-form, #invite-reinforcement-form');
  inviteForms.forEach((inviteForm) => {
    if (inviteForm.dataset.inviteSubmitBound !== '1') {
      inviteForm.dataset.inviteSubmitBound = '1';
      inviteForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        
        const formData = new URLSearchParams(new FormData(inviteForm));
        const submitBtn = inviteForm.querySelector('input[type="submit"]');
        if (submitBtn) submitBtn.disabled = true;

        try {
          const response = await fetch(inviteForm.action, {
            method: 'POST',
            headers: {
              'Content-Type': 'application/x-www-form-urlencoded',
              'Accept': 'application/json',
            },
            body: formData,
          });
          
          const data = await response.json();
          if (data.success) {
            alert('Project invite sent!');
          } else {
            alert('Failed to send invite: ' + (data.message || 'Unknown error'));
          }
        } catch (error) {
          console.error('invite-error:', error);
          alert('An error occurred while sending the invite.');
        } finally {
          if (submitBtn) submitBtn.disabled = false;
        }
      });
    }
  });

  if (dmUnreadCount) {
    updateUnreadDMCount();
    window.dmUnreadInterval = window.setInterval(updateUnreadDMCount, 5000);
  }

  if (!dmPanel || !dmForm || !dmThread || !dmTargetLabel || !dmTargetInput) {
    return;
  }

  dmInboxLinks.forEach((link) => {
    if (link.dataset.dmInboxBound === '1') {
      return;
    }
    link.dataset.dmInboxBound = '1';

    link.addEventListener('click', (event) => {
      const href = link.getAttribute('href') || '';
      if (href === '' || href === 'javascript:void(0);') {
        event.preventDefault();
        dmPanel.style.display = dmPanel.style.display === 'none' ? 'block' : 'none';
        initPushNotifications();
      }
    });
  });

  if (dmTargetInput.value.trim() !== '') {
    const targetUser = dmTargetInput.value.trim();
    dmPanel.style.display = 'block';
    dmTargetLabel.textContent = targetUser;
    
    const inviteTargetInput = document.getElementById('invite-target-user-input');
    if (inviteTargetInput) {
      inviteTargetInput.value = targetUser;
    }
    
    loadDMThread(targetUser);
    if (window.dmThreadInterval) {
      window.clearInterval(window.dmThreadInterval);
    }
    window.dmThreadInterval = window.setInterval(() => loadDMThread(targetUser), 3000);
  }

  attachDMOpenButtons(dmButtons, dmPanel, dmTargetLabel, dmTargetInput);



  if (dmForm.dataset.dmSubmitBound === '1') {
    return;
  }
  dmForm.dataset.dmSubmitBound = '1';

  const dmSubmitBtn = dmForm.querySelector('input[type="submit"]');
  if (dmSubmitBtn) {
    dmSubmitBtn.addEventListener('click', () => {
      initPushNotifications();
    });
  }

  dmForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    initPushNotifications();

    const targetUser = dmTargetInput.value.trim();
    const messageField = document.getElementById('dm-message-input');
    const message = messageField?.value.trim() || '';
    const ibUID = getCurrentIBUID();
    const projectIdInput = document.getElementById('dm-project-id-input');
    const projectId = projectIdInput ? projectIdInput.value.trim() : '';

    if ((!targetUser && !projectId) || !message || Number.isNaN(ibUID)) {
      setDMStatus(dmStatus, false, 'Target user/project and message are required');
      return;
    }

    let action = '/v1/dm/send';
    let payload = null;

    try {
      const myKey = await ensureLocalE2eeKey({ interactive: true });
      if (!myKey) {
        setDMStatus(dmStatus, false, 'Set up or unlock your post-quantum passphrase to send encrypted DMs.');
        return;
      }

      const wasm = await getE2eeWasm();

      if (projectId) {
        const keysResp = await fetch(`/v1/keys/project/${encodeURIComponent(projectId)}`, {
          method: 'GET',
          headers: { 'Accept': 'application/json' },
        });
        const keysData = await parseJsonResponse(keysResp);
        if (!keysData.success || !Array.isArray(keysData.members)) {
          setDMStatus(dmStatus, false, keysData.message || 'Failed to fetch project member keys');
          return;
        }

        const activeRecipients = keysData.members
          .filter((m) => m.has_key && m.key_id && m.public_key_b64)
          .map((m) => ({
            uid: m.uid,
            key_id: m.key_id,
            public_key_b64: m.public_key_b64,
          }));

        if (!activeRecipients.some((m) => m.uid === ibUID)) {
          activeRecipients.push({
            uid: ibUID,
            key_id: myKey.key_id,
            public_key_b64: myKey.public_key_b64,
          });
        }

        const envelopeJson = wasm.encrypt_project_dm_envelope(message, JSON.stringify(activeRecipients));
        const parsedEnv = JSON.parse(envelopeJson);
        action = '/v1/project/dm/send';
        payload = {
          project_id: parseInt(projectId, 10),
          e2ee_ciphertext_b64: parsedEnv.ciphertext,
          e2ee_nonce_b64: parsedEnv.nonce,
          e2ee_keys: parsedEnv.keys,
        };
      } else {
        const recResp = await fetch(`/v1/keys/user/${encodeURIComponent(targetUser)}`, {
          method: 'GET',
          headers: { 'Accept': 'application/json' },
        });
        const recData = await parseJsonResponse(recResp);
        if (!recData.success) {
          setDMStatus(dmStatus, false, recData.message || 'Failed to fetch recipient public key');
          return;
        }
        if (!recData.has_key || !recData.key_id || !recData.public_key_b64) {
          setDMStatus(dmStatus, false, `${targetUser} has not set up their post-quantum E2EE key yet.`);
          return;
        }

        const e2eeEnvelope = wasm.encrypt_dm_envelope(
          message,
          recData.key_id,
          recData.public_key_b64,
          myKey.key_id,
          myKey.public_key_b64
        );
        payload = {
          target_user: targetUser,
          e2ee_envelope: e2eeEnvelope,
        };
      }

      const response = await fetch(action, {
        method: dmForm.method,
        headers: {
          'Content-Type': 'application/json',
          'Accept': 'application/json',
          'ib-uid': String(ibUID),
        },
        body: JSON.stringify(payload),
      });

      const data = await parseJsonResponse(response);
      if (data.success === true) {
        messageField.value = '';
        setDMStatus(dmStatus, true, data.message || 'Message sent');
        await loadDMThread(targetUser);
        await updateUnreadDMCount();
      } else {
        setDMStatus(dmStatus, false, data.message || 'Failed to send message');
      }
    } catch (error) {
      setDMStatus(dmStatus, false, String(error));
      console.error('dm-send-error:', error);
    }
  });

  const dmMessageInput = document.getElementById('dm-message-input');
  if (dmMessageInput) {
    if (dmMessageInput.dataset.typingBound !== '1') {
      dmMessageInput.dataset.typingBound = '1';
      let typingTimer = null;
      dmMessageInput.addEventListener('input', () => {
        if (!typingTimer) {
          const targetUser = dmTargetInput.value.trim();
          if (targetUser) {
            fetch('/v1/dm/typing', {
              method: 'POST',
              headers: {
                'Content-Type': 'application/json',
                'Accept': 'application/json',
                'ib-uid': String(getCurrentIBUID()),
              },
              body: JSON.stringify({ target_user: targetUser }),
            }).catch(() => { });
          }
          typingTimer = setTimeout(() => { typingTimer = null; }, 3000);
        }
      });
    }
  }

  // Emoji Picker Logic
  const emojiBtn = document.getElementById('emoji-btn');
  const emojiPicker = document.getElementById('emoji-picker');
  if (emojiBtn && emojiPicker) {
    if (emojiBtn.dataset.bound !== '1') {
      emojiBtn.dataset.bound = '1';
      emojiBtn.addEventListener('click', (e) => {
        e.preventDefault();
        emojiPicker.style.display = emojiPicker.style.display === 'none' ? 'grid' : 'none';
      });

      emojiPicker.addEventListener('click', (e) => {
        if (e.target.tagName === 'SPAN') {
          const emoji = e.target.textContent;
          if (dmMessageInput) {
            const start = dmMessageInput.selectionStart;
            const end = dmMessageInput.selectionEnd;
            const text = dmMessageInput.value;
            dmMessageInput.value = text.slice(0, start) + emoji + text.slice(end);
            dmMessageInput.selectionStart = dmMessageInput.selectionEnd = start + emoji.length;
            dmMessageInput.focus();
            emojiPicker.style.display = 'none';
          }
        }
      });
    }
  }
}

function attachDMOpenButtons(buttons, dmPanel, dmTargetLabel, dmTargetInput) {
  buttons.forEach((button) => {
    if (button.dataset.dmButtonBound === '1') {
      return;
    }
    button.dataset.dmButtonBound = '1';

    button.addEventListener('click', (event) => {
      event.preventDefault();
      const targetUser = button.dataset.targetUser;
      if (!targetUser) {
        return;
      }

      dmPanel.style.display = 'block';
      dmTargetLabel.textContent = targetUser;
      dmTargetInput.value = targetUser;
      
      const dmTitleWrapper = document.getElementById('dm-title-wrapper');
      const projTitleWrapper = document.getElementById('proj-title-wrapper');
      if (dmTitleWrapper) dmTitleWrapper.style.display = '';
      if (projTitleWrapper) projTitleWrapper.style.display = 'none';

      const projectIdInput = document.getElementById('dm-project-id-input');
      if (projectIdInput) projectIdInput.value = '';

      const inviteForm = document.getElementById('invite-reinforcement-form');
      if (inviteForm) inviteForm.style.display = 'inline-block';
      
      const inviteTargetInput = document.getElementById('invite-target-user-input');
      if (inviteTargetInput) {
        inviteTargetInput.value = targetUser;
      }
      
      loadDMThread(targetUser);
      if (window.dmThreadInterval) {
        window.clearInterval(window.dmThreadInterval);
      }
      window.dmThreadInterval = window.setInterval(() => loadDMThread(targetUser), 3000);
    });
  });
}

async function updateUnreadDMCount() {
  const unreadCountNode = document.getElementById('dm-unread-count');

  if (!unreadCountNode) {
    return;
  }

  try {
    const response = await fetch(`/v1/dm/unreadcount`, {
      method: 'GET',
      cache: 'no-store',
      headers: {
        'Accept': 'application/json',
      },
    });

    const data = await response.json();
    if (data.success === true) {
      unreadCountNode.textContent = String(data.unread_count);
      unreadCountNode.style.color = data.unread_count > 0 ? '#ff3300' : '#33cc44';
    }
  } catch (error) {
    console.error('dm-unread-error:', error);
  }
}

async function loadDMThread(targetUser) {
  const dmThread = document.getElementById('dm-thread');
  const ibUID = getCurrentIBUID();
  const projectIdInput = document.getElementById('dm-project-id-input');
  const projectId = projectIdInput ? projectIdInput.value.trim() : '';

  if (!dmThread || (!targetUser && !projectId) || Number.isNaN(ibUID)) {
    return;
  }

  try {
    let endpoint = `/v1/dm/messages?target_user=${encodeURIComponent(targetUser)}`;
    if (projectId) {
      endpoint = `/v1/project/dm/messages?project_id=${projectId}`;
    }

    const response = await fetch(endpoint, {
      method: 'GET',
      headers: {
        'Accept': 'application/json',
        'ib-uid': String(ibUID),
      },
    });

    const data = await response.json();
    if (data.success !== true) {
      return;
    }

    if (!Array.isArray(data.messages) || data.messages.length === 0) {
      const emptySig = JSON.stringify({ targetUser, projectId, empty: true });
      if (dmThread.dataset.threadSig !== emptySig) {
        dmThread.dataset.threadSig = emptySig;
        dmThread.innerHTML = '<p><em>:[[ :no-direct-messages: ]]:</em></p>';
      }
      await updateUnreadDMCount();
    } else {
      const hasE2ee = data.messages.some((m) => m.encryption_version === 2);
      let myKey = null;
      let wasm = null;
      if (hasE2ee) {
        myKey = await getLocalPqKey(ibUID);
        if (!myKey && !window.__ibE2eePromptedOnce) {
          myKey = await ensureLocalE2eeKey({ interactive: true, autoOnlyOnce: true });
        }
        if (myKey) {
          wasm = await getE2eeWasm();
        }
      }

      const threadSig = JSON.stringify({
        targetUser,
        projectId,
        unlocked: Boolean(myKey && wasm),
        msgs: data.messages.map((m) => [m.id, m.is_read, m.encryption_version]),
      });

      if (dmThread.dataset.threadSig !== threadSig) {
        let hasLockedMessage = false;
        dmThread.innerHTML = data.messages.map((message) => {
          const senderClass = message.is_mine ? 'dm-message dm-message-mine' : 'dm-message dm-message-theirs';
          const readReceipt = (message.is_mine && message.is_read) ? '<span class="read-receipt">✓✓</span>' : '';
          let bodyHtml = message.message;

          if (message.encryption_version === 2) {
            if (myKey && wasm) {
              try {
                let plaintext = '';
                if (projectId && message.e2ee_ciphertext_b64 && message.e2ee_nonce_b64 && message.e2ee_kem_ciphertext_b64 && message.e2ee_wrapped_cek_b64) {
                  plaintext = wasm.decrypt_project_dm_envelope(
                    message.e2ee_ciphertext_b64,
                    message.e2ee_nonce_b64,
                    message.e2ee_kem_ciphertext_b64,
                    message.e2ee_wrapped_cek_b64,
                    ibUID,
                    message.e2ee_key_id || myKey.key_id,
                    myKey.private_seed_b64
                  );
                } else if (message.e2ee_envelope) {
                  plaintext = wasm.decrypt_dm_envelope(
                    message.e2ee_envelope,
                    myKey.private_seed_b64,
                    Boolean(message.is_mine)
                  );
                } else {
                  plaintext = '[Encrypted message unavailable]';
                }
                bodyHtml = renderSafeDMText(plaintext);
              } catch (decErr) {
                console.error('e2ee-decrypt-error:', decErr);
                bodyHtml = '<em>[Unable to decrypt E2EE message with current key]</em>';
              }
            } else {
              hasLockedMessage = true;
              bodyHtml = '<em>[Encrypted E2EE message — unlock your passphrase to read]</em>';
            }
          }

          return `
            <div class="${senderClass}">
              <p class="dm-message-meta"><strong>${escapeHTML(message.sender_user)}</strong> <span>${escapeHTML(message.timestamp)}</span> ${readReceipt}</p>
              <div class="dm-message-body" style="word-wrap: break-word;">${bodyHtml}</div>
            </div>`;
        }).join('');

        dmThread.dataset.threadSig = threadSig;
        dmThread.scrollTop = dmThread.scrollHeight;

        if (hasLockedMessage) {
          const dmStatus = document.getElementById('dm-message-status');
          if (dmStatus && !dmStatus.querySelector('#e2ee-unlock-btn')) {
            dmStatus.innerHTML = '<button type="button" id="e2ee-unlock-btn" style="cursor:pointer;">Unlock Post-Quantum DMs</button>';
            const unlockBtn = document.getElementById('e2ee-unlock-btn');
            if (unlockBtn) {
              unlockBtn.addEventListener('click', async () => {
                const unlocked = await ensureLocalE2eeKey({ interactive: true });
                if (unlocked) {
                  dmStatus.textContent = '';
                  await loadDMThread(targetUser);
                }
              });
            }
          }
        }
      }

      await updateUnreadDMCount();
    }

    const typingIndicator = document.getElementById('dm-typing-indicator');
    if (typingIndicator) {
      typingIndicator.style.display = data.is_typing ? 'block' : 'none';
      if (data.is_typing) {
        dmThread.scrollTop = dmThread.scrollHeight;
      }
    }
  } catch (error) {
    console.error('dm-thread-error:', error);
  }
}

function escapeHTML(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function setDMStatus(node, success, message) {
  if (!node) {
    return;
  }

  const cssClass = success ? 'success' : 'failure';
  node.innerHTML = `<em class="${cssClass}">${escapeHTML(message)}</em>`;
}

function urlBase64ToUint8Array(base64String) {
  const padding = '='.repeat((4 - base64String.length % 4) % 4);
  const base64 = (base64String + padding)
    .replace(/\-/g, '+')
    .replace(/_/g, '/');

  const rawData = window.atob(base64);
  const outputArray = new Uint8Array(rawData.length);

  for (let i = 0; i < rawData.length; ++i) {
    outputArray[i] = rawData.charCodeAt(i);
  }
  return outputArray;
}

function attachGlobalPushInitializer() {
  const initPushOnFirstClick = () => {
    initPushNotifications();
    document.removeEventListener('click', initPushOnFirstClick);
    document.removeEventListener('touchstart', initPushOnFirstClick);
  };

  // Attach to the very first interaction to satisfy strict browser gesture requirements
  document.addEventListener('click', initPushOnFirstClick);
  document.addEventListener('touchstart', initPushOnFirstClick, { passive: true });
}

async function initPushNotifications() {
  try {
    if (!('serviceWorker' in navigator) || !('PushManager' in window)) {
      return;
    }

    if (Notification.permission === 'denied') {
      return;
    }

    const permission = await Notification.requestPermission();
    if (permission !== 'granted') {
      console.log('Push notification permission denied.');
      return;
    }

    let registration;
    try {
      registration = await navigator.serviceWorker.register('/sw.js');
      await navigator.serviceWorker.ready;
    } catch (e) {
      console.error('Service worker registration failed:', e);
      return;
    }

    // Force an update to ensure the latest sw.js is active
    try {
      await registration.update();
    } catch (e) {
      console.error('Failed to update service worker:', e);
    }

    const keyResponse = await fetch('/v1/push/public-key');
    if (!keyResponse.ok) {
      console.error('Failed to fetch VAPID public key');
      return;
    }
    const vapidPublicKey = await keyResponse.text();
    const applicationServerKey = urlBase64ToUint8Array(vapidPublicKey.trim());

    let subscription;
    try {
      subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: applicationServerKey
      });
    } catch (subError) {
      console.warn('Subscribe failed, attempting to unsubscribe existing and retry:', subError);
      const existingSub = await registration.pushManager.getSubscription();
      if (existingSub) {
        await existingSub.unsubscribe();
      }
      subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: applicationServerKey
      });
    }

    const subJson = subscription.toJSON();
    const payload = {
      endpoint: subJson.endpoint,
      keys: {
        p256dh: subJson.keys.p256dh,
        auth: subJson.keys.auth
      }
    };

    const subscribeResponse = await fetch('/v1/push/subscribe', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json'
      },
      body: JSON.stringify(payload)
    });

    if (subscribeResponse.ok) {
      console.log('Push subscription saved successfully.');
    } else {
      console.error('Failed to save push subscription to backend.');
    }
  } catch (error) {
    console.error('Failed to initialize push notifications:', error);
  }
}

function attachCopyLinkEventListener() {
  const copyLinks = document.querySelectorAll('.copy-link');

  copyLinks.forEach((link) => {
    if (link.dataset.listenerBound === '1') return;
    link.dataset.listenerBound = '1';

    link.addEventListener('click', async (event) => {
      event.preventDefault();

      try {
        await navigator.clipboard.writeText(window.location.href);
      } catch (error) {
        console.log('Failed to copy link: ', error);
      }
    });
  });
}

function getLastPathSegment(urlString) {
  const segments = new URL(urlString).pathname.split('/').filter(Boolean);
  return segments.length > 0 ? segments[segments.length - 1] : '';
}

function attachSelectUserEventListener() {
  const selectUserLinks = document.querySelectorAll('.select-user');
  const selectUserForm = document.getElementById('select-user-form');
  const ibUID = selectUserForm.querySelector('input[name="ibuid"]').value;
  const ibAuthToken = selectUserForm.querySelector('input[name="ibauthtoken"]').value;

  selectUserLinks.forEach((link) => {
    link.addEventListener('click', async (event) => {
      event.preventDefault();
      const path = getLastPathSegment(link.href);

      const headers = {
        'Content-Type': 'application/json',
        'Accept': 'text/html',
        'ib-uid': ibUID,
        'ib-authtoken': ibAuthToken,
        'ib-selecteduser': path
      };

      try {
        const params = new URLSearchParams({
          'ibuid': ibUID,
          'ibauthtoken': ibAuthToken,
          'ibselecteduser': path
        });

        const response = await fetch(`${selectUserForm.action}?${params.toString()}`, {
          method: 'GET',
          headers: headers
        });

        const data = await response.text();
        generateIBFormSuccess(data);
      } catch (error) {
        console.log('select-user-message:', error);
        console.error('select-user-message:', error);
      }
    });
  });
}

function attachNewPostEventListener() {
  const links = document.querySelectorAll('a.post-form-display');
  const postFormSection = document.getElementById('post-form-section');
  const ibPostForm = document.querySelector('#post-form');
  const cancelButton = document.getElementById('post-cancel');

  if (!postFormSection || !ibPostForm || !cancelButton) {
    return;
  }

  characterCounter('post-character-count');

  for (let link of links) {
    link.addEventListener('click', (event) => {
      event.preventDefault();
      postFormSection.style.display = 'block'; // display the form section
      window.scrollTo({ top: 0, behavior: 'smooth' });
    });
  }

  cancelButton.addEventListener('click', (event) => {
    postFormSection.style.display = 'none'; // hide the form section
  });

  ibPostForm.addEventListener('submit', (event) => {
    event.preventDefault();

    let ibUsername = '';
    const ibUID = Number(ibPostForm.querySelector('input[name="ib_uid"]').value);
    const ibUser = ibPostForm.querySelector('input[name="ib_user"]').value;
    const post = ibPostForm.querySelector('[name="post"]').value;

    if (Number.isNaN(ibUID)) {
      generateIBFormMessageFailure('post-message', 'Invalid user id');
      return;
    }

    fetch(ibPostForm.action, {
      method: ibPostForm.method,
      headers: {
        'Content-Type': 'application/json',
        'Accept': 'application/json',
        'ib-uid': ibUID
      },
      body: JSON.stringify({ 'ib_uid': ibUID, 'ib_user': ibUser, 'post': post }),
    })
      .then(async response => {
        ibUsername = response.headers.get('ib_user');
        return response.json();
      })
      .then(data => {
        if (data.success === true) {
          generateIBFormMessageSuccess('post-message', data.message);
          generateIBPostFormSuccess(ibUsername, ibUID);
        } else if (data.success === false) {
          generateIBFormMessageFailure('post-message', data.message);
        }
      })
      .catch(error => generateIBFormMessageFailure('post-message', error))
  });

  const ibPollForm = document.querySelector('#poll-form');
  const pollCancelButton = ibPollForm ? ibPollForm.querySelector('.post-cancel') : null;

  if (ibPollForm && pollCancelButton) {
    pollCancelButton.addEventListener('click', (event) => {
      postFormSection.style.display = 'none'; // hide the form section
      document.getElementById('poll-form').style.display = 'none';
      document.getElementById('post-form').style.display = '';
      const toggleLink = document.querySelector('#poll-form-section a');
      if (toggleLink) toggleLink.innerText = ':[[ :create-poll: ]]:';
    });

    ibPollForm.addEventListener('submit', (event) => {
      event.preventDefault();

      let ibUsername = '';
      const ibUID = Number(ibPollForm.querySelector('input[name="ib_uid"]').value);
      const ibUser = ibPollForm.querySelector('input[name="ib_user"]').value;
      const question = ibPollForm.querySelector('[name="question"]').value;
      const option1 = ibPollForm.querySelector('[name="option1"]').value;
      const option2 = ibPollForm.querySelector('[name="option2"]').value;
      const option3 = ibPollForm.querySelector('[name="option3"]').value;
      const option4 = ibPollForm.querySelector('[name="option4"]').value;

      if (Number.isNaN(ibUID)) {
        generateIBFormMessageFailure('post-message', 'Invalid user id');
        return;
      }

      fetch(ibPollForm.action, {
        method: ibPollForm.method,
        headers: {
          'Content-Type': 'application/json',
          'Accept': 'application/json',
          'ib-uid': ibUID
        },
        body: JSON.stringify({ 
          'ib_uid': ibUID, 
          'ib_user': ibUser, 
          'post': question,
          'option_1': option1,
          'option_2': option2,
          'option_3': option3,
          'option_4': option4
        }),
      })
        .then(async response => {
          ibUsername = response.headers.get('ib_user');
          return response.json();
        })
        .then(data => {
          if (data.success === true) {
            generateIBFormMessageSuccess('post-message', data.message);
            generateIBPostFormSuccess(ibUsername, ibUID);
          } else if (data.success === false) {
            generateIBFormMessageFailure('post-message', data.message);
          }
        })
        .catch(error => generateIBFormMessageFailure('post-message', error))
    });
  }
}

window.togglePollForm = function() {
  const postForm = document.getElementById('post-form');
  const pollForm = document.getElementById('poll-form');
  const toggleLink = document.querySelector('#poll-form-section a');
  if (postForm && pollForm) {
    if (postForm.style.display !== 'none') {
      postForm.style.display = 'none';
      pollForm.style.display = 'block';
      if (toggleLink) toggleLink.innerText = ':[[ :create-post: ]]:';
    } else {
      postForm.style.display = '';
      pollForm.style.display = 'none';
      if (toggleLink) toggleLink.innerText = ':[[ :create-poll: ]]:';
    }
  }
};

function attachAcknowledgePostEventListener() {
  const acknowledgeLinks = document.querySelectorAll('.ack-post');

  acknowledgeLinks.forEach((link) => {
    if (link.dataset.listenerBound === '1') return;
    link.dataset.listenerBound = '1';

    link.addEventListener('click', (event) => {
      event.preventDefault();

      const acknowledgeForm = link.closest('.post')?.querySelector('.ack-post-form');
      if (acknowledgeForm) {
        acknowledgeForm.requestSubmit();
      }
    });
  });
}

function attachSelectPostEventListener() {
  const selectPostLinks = document.querySelectorAll('.show-post');

  selectPostLinks.forEach((link) => {
    if (link.dataset.listenerBound === '1') return;
    link.dataset.listenerBound = '1';

    link.addEventListener('click', (event) => {
      event.preventDefault();

      const showPostForm = link.closest('.post')?.querySelector('.show-post-form');
      if (showPostForm) {
        showPostForm.requestSubmit();
      }
    });
  });
}

function attachProHomeEventListener() {
  const selectUserLinks = document.querySelectorAll('.pro-home-display');
  const selectUserForm = document.getElementById('select-user-form');
  const ibUID = selectUserForm.querySelector('input[name="ibuid"]').value;
  const ibAuthToken = selectUserForm.querySelector('input[name="ibauthtoken"]').value;

  selectUserLinks.forEach((link) => {
    link.addEventListener('click', async (event) => {
      event.preventDefault();
      const path = getLastPathSegment(link.href);

      const headers = {
        'Content-Type': 'application/json',
        'Accept': 'text/html',
        'ib-uid': ibUID,
        'ib-authtoken': ibAuthToken,
        'ib-selecteduser': path
      };

      try {
        const params = new URLSearchParams({
          'ibuid': ibUID,
          'ibauthtoken': ibAuthToken,
          'ibselecteduser': path
        });

        const response = await fetch(`${selectUserForm.action}?${params.toString()}`, {
          method: 'GET',
          headers: headers
        });

        const data = await response.text();
        generateIBFormSuccess(data);

      } catch (error) {
        generateIBFormMessageFailure('edit-pro-message', error);
        console.error('Error:', error);
      }
    });
  });
}

function attachEditPostEventListener() {
  const editPostLinks = document.querySelectorAll('.edit-post');

  editPostLinks.forEach((link) => {
    if (link.dataset.listenerBound === '1') return;
    link.dataset.listenerBound = '1';

    link.addEventListener('click', (event) => {
      event.preventDefault();

      const editPostForm = link.closest('.post')?.querySelector('.edit-post-form');
      if (editPostForm) {
        editPostForm.requestSubmit();
      }
    });
  });
}

function attachDeletePostEventListener() {
  const deletePostLinks = document.querySelectorAll('.delete-post');

  deletePostLinks.forEach((link) => {
    if (link.dataset.listenerBound === '1') return;
    link.dataset.listenerBound = '1';

    link.addEventListener('click', (event) => {
      event.preventDefault();

      const deletePostForm = link.closest('.post')?.querySelector('.delete-post-form');

      if (deletePostForm) {
        deletePostForm.requestSubmit();
      }
    });
  });
}

function attachShowEditProEventListener() {
  const showEditProLinks = document.querySelectorAll('.show-edit-profile');
  const editProForm = document.getElementById('edit-profile-form');

  if (!editProForm) {
    return;
  }

  showEditProLinks.forEach((link) => {
    link.addEventListener('click', (event) => {
      event.preventDefault();
      editProForm.requestSubmit();
    });
  });
}

function attachEditProEventListener() {
  const ibEditProForm = document.querySelector('#editpro');

  ibEditProForm.addEventListener('submit', (event) => {
    event.preventDefault();

    const ibUID = ibEditProForm.querySelector('input[name="ibuid"]').value;
    const ibAuthToken = ibEditProForm.querySelector('input[name="ibauthtoken"]').value;
    const ibIBP = ibEditProForm.querySelector('input[name="ibibp"]').value;
    const ibLocation = ibEditProForm.querySelector('input[name="iblocation"]').value;
    const ibServices = ibEditProForm.querySelector('input[name="ibservices"]').value;
    const ibWebsite = ibEditProForm.querySelector('input[name="ibwebsite"]').value;
    const ibGitHub = ibEditProForm.querySelector('input[name="ibgithub"]').value;

    fetch(ibEditProForm.action, {
      method: ibEditProForm.method,
      headers: {
        'Content-Type': 'application/json',
        'Accept': 'text/html',
        'ib-uid': ibUID,
        'ib-authtoken': ibAuthToken
      },
      body: JSON.stringify({ 'ibuid': ibUID, 'ibauthtoken': ibAuthToken, 'ibibp': ibIBP, 'iblocation': ibLocation, 'ibservices': ibServices, 'ibwebsite': ibWebsite, 'ibgithub': ibGitHub })
    })
      .then(async response => {
        for (let [key, value] of response.headers.entries()) {
          console.log(`${key}: ${value}`);
        }

        await response.text();
      })
      .then(data => generateIBFormSuccess(data))
      .catch(error => generateIBFormMessageFailure('edit-pro-message', error))
  });
}

function characterCounter(counter) {
  const textFieldPost = document.querySelector('[name="post"]');
  const charCountDiv = document.getElementById(`${counter}`);

  if (!textFieldPost || !charCountDiv) {
    return;
  }

  textFieldPost.addEventListener('input', (event) => {
    const charCountPost = event.target.value.length;
    charCountDiv.textContent = charCountPost + '/4096';
    if (charCountPost > 4096) {
      charCountDiv.style.color = 'red';
    } else if (charCountPost > 4000) {
      charCountDiv.style.color = 'yellow';
    } else {
      charCountDiv.style.color = 'green';
    }
  });

  textFieldPost.addEventListener('focus', () => {
    charCountDiv.textContent = '0/4096';
  });
}

function generateIBFormMessageSuccess(id, content) {
  document.getElementById(`${id}`).innerHTML = `
  <em class="success">${content}</em>`;
}

function generateIBFormMessageFailure(id, content) {
  document.getElementById(`${id}`).innerHTML = `
  <em class="failure">${content}</em>`;
}

function generateIBPostFormSuccess(ibUser, ibUID) {
  const headers = new Headers();
  headers.append('ib-uid', ibUID);

  fetch(`/v1/profile/${ibUser}`, {
    method: 'GET',
    headers: headers
  })
    .then(response => response.text())
    .then(data => {
      generateIBFormSuccess(data);
    })
    .catch(error => {
      console.error('Error:', error);
    });
  attachEventListeners();
}

function generateIBFormSuccess(content) {
  if (content !== undefined) {
    document.documentElement.innerHTML = content;
  }
  attachEventListeners();
}

function attachPostsInfiniteScrollEventListener() {
  const section = document.getElementById('selected-user-posts-section');
  const sentinel = document.getElementById('posts-load-sentinel');
  if (!section || !sentinel) return;

  const ibUID = section.dataset.ibUid;
  const ibUser = section.dataset.ibUser;
  if (!ibUID || !ibUser) return;

  const feedType = section.dataset.feedType || 'profile';

  let loading = false;

  const observer = new IntersectionObserver(async (entries) => {
    if (!entries[0].isIntersecting || loading) return;
    loading = true;

    try {
      let data;

      if (feedType === 'warroom') {
        const params = new URLSearchParams({
          ib_uid: ibUID,
          ib_user: ibUser,
          offset: section.dataset.warRoomOffset || '0',
          limit: '20'
        });
        const resp = await fetch(`/api/v1/warroom/posts?${params}`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        data = await resp.json();
        if (typeof data.next_offset === 'number') {
          section.dataset.warRoomOffset = String(data.next_offset);
        }
      } else {
        const allPosts = Array.from(section.querySelectorAll('.post[data-timestamp]'));
        const lastPost = allPosts[allPosts.length - 1];
        const beforeTimestamp = lastPost ? lastPost.dataset.timestamp : '';
        const params = new URLSearchParams({ ib_uid: ibUID, ib_user: ibUser });
        if (beforeTimestamp) params.set('before_timestamp', beforeTimestamp);
        const resp = await fetch(`/api/v1/posts?${params}`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        data = await resp.json();
      }

      if (data.posts_html) {
        sentinel.insertAdjacentHTML('beforebegin', data.posts_html);
        attachAcknowledgePostEventListener();
        attachDeletePostEventListener();
        attachEditPostEventListener();
        attachSelectPostEventListener();
        attachUsernameHoverCardEventListener();
        attachCopyLinkEventListener();
        attachPinPostEventListener();
      }
      if (!data.has_more) {
        observer.disconnect();
        sentinel.remove();
      } else {
        const newSentinel = document.createElement('div');
        newSentinel.id = sentinel.id;
        sentinel.replaceWith(newSentinel);
        observer.disconnect();
        attachPostsInfiniteScrollEventListener();
      }
    } catch (e) {
      console.error('posts-scroll-error:', e);
    }
    loading = false;
  }, { rootMargin: '300px' });

  observer.observe(sentinel);
}

function attachFollowersInfiniteScrollEventListener() {
  const section = document.getElementById('followers-section');
  const container = document.getElementById('followers-container');
  const sentinel = document.getElementById('followers-load-sentinel');
  if (!section || !container || !sentinel) return;

  const ibUID = section.dataset.ibUid;
  if (!ibUID) return;

  let loading = false;

  const observer = new IntersectionObserver(async (entries) => {
    if (!entries[0].isIntersecting || loading) return;
    loading = true;

    try {
      const params = new URLSearchParams({
        ib_uid: ibUID,
        offset: section.dataset.followersOffset || '0',
        limit: '20'
      });

      const resp = await fetch(`/api/v1/followers?${params}`);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();

      if (data.followers_html) {
        sentinel.insertAdjacentHTML('beforebegin', data.followers_html);
        const dmButtons = container.querySelectorAll('.open-dm');
        const dmPanel = document.getElementById('dm-panel');
        const dmTargetLabel = document.getElementById('dm-target-user');
        const dmTargetInput = document.getElementById('dm-target-user-input');
        if (dmPanel && dmTargetLabel && dmTargetInput) {
          attachDMOpenButtons(dmButtons, dmPanel, dmTargetLabel, dmTargetInput);
        }
        attachUsernameHoverCardEventListener();
      }

      if (typeof data.next_offset === 'number') {
        section.dataset.followersOffset = String(data.next_offset);
      }

      if (!data.has_more) {
        observer.disconnect();
        sentinel.remove();
      } else {
        const newSentinel = document.createElement('div');
        newSentinel.id = sentinel.id;
        sentinel.replaceWith(newSentinel);
        observer.disconnect();
        attachFollowersInfiniteScrollEventListener();
      }
    } catch (e) {
      console.error('followers-scroll-error:', e);
    }

    loading = false;
  }, { rootMargin: '300px' });

  observer.observe(sentinel);
}

function attachDMContactsInfiniteScrollEventListener() {
  const contactList = document.getElementById('dm-contact-list');
  const sentinel = document.getElementById('dm-contacts-load-sentinel');
  if (!contactList || !sentinel) return;

  const ibUID = contactList.dataset.ibUid;
  const ibUser = contactList.dataset.ibUser;
  if (!ibUID || !ibUser) return;

  let loading = false;

  const observer = new IntersectionObserver(async (entries) => {
    if (!entries[0].isIntersecting || loading) return;
    loading = true;

    try {
      const searchInput = document.getElementById('dm-contact-search');
      const searchVal = searchInput ? searchInput.value.trim() : '';

      const params = new URLSearchParams({
        ib_uid: ibUID,
        ib_user: ibUser,
        offset: contactList.dataset.contactsOffset || '0',
        limit: '20'
      });
      if (searchVal) {
        params.append('search', searchVal);
      }

      const resp = await fetch(`/api/v1/inbox/contacts?${params}`);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();

      if (data.contacts_html) {
        sentinel.insertAdjacentHTML('beforebegin', data.contacts_html);

        const dmButtons = contactList.querySelectorAll('.open-dm');
        const dmPanel = document.getElementById('dm-panel');
        const dmTargetLabel = document.getElementById('dm-target-user');
        const dmTargetInput = document.getElementById('dm-target-user-input');
        if (dmPanel && dmTargetLabel && dmTargetInput) {
          attachDMOpenButtons(dmButtons, dmPanel, dmTargetLabel, dmTargetInput);
        }
      }

      if (typeof data.next_offset === 'number') {
        contactList.dataset.contactsOffset = String(data.next_offset);
      }

      if (!data.has_more) {
        observer.disconnect();
        sentinel.remove();
      }
    } catch (e) {
      console.error('dm-contacts-scroll-error:', e);
    }

    loading = false;
  }, { rootMargin: '300px' });

  observer.observe(sentinel);
}

function attachDMContactSearchEventListener() {
  const searchInput = document.getElementById('dm-contact-search');
  const contactList = document.getElementById('dm-contact-list');
  if (!searchInput || !contactList) return;

  const ibUID = contactList.dataset.ibUid;
  const ibUser = contactList.dataset.ibUser;
  if (!ibUID || !ibUser) return;

  let debounceTimer = null;

  searchInput.addEventListener('input', () => {
    if (debounceTimer) {
      clearTimeout(debounceTimer);
    }

    debounceTimer = setTimeout(async () => {
      try {
        const searchVal = searchInput.value.trim();
        const params = new URLSearchParams({
          ib_uid: ibUID,
          ib_user: ibUser,
          offset: '0',
          limit: '20'
        });
        if (searchVal) {
          params.append('search', searchVal);
        }

        const resp = await fetch(`/api/v1/inbox/contacts?${params}`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        const data = await resp.json();

        // Clear existing list but retain the sentinel format logic
        contactList.innerHTML = data.contacts_html || '';

        let sentinel = document.getElementById('dm-contacts-load-sentinel');
        if (data.has_more) {
          if (!sentinel) {
            sentinel = document.createElement('div');
            sentinel.id = 'dm-contacts-load-sentinel';
            contactList.appendChild(sentinel);
            // Re-attach infinite scroll observer to new sentinel by calling the function again
            attachDMContactsInfiniteScrollEventListener();
          }
        } else if (sentinel) {
          sentinel.remove();
        }

        contactList.dataset.contactsOffset = String(data.next_offset || 0);

        const dmButtons = contactList.querySelectorAll('.open-dm');
        const dmPanel = document.getElementById('dm-panel');
        const dmTargetLabel = document.getElementById('dm-target-user');
        const dmTargetInput = document.getElementById('dm-target-user-input');
        if (dmPanel && dmTargetLabel && dmTargetInput) {
          attachDMOpenButtons(dmButtons, dmPanel, dmTargetLabel, dmTargetInput);
        }

      } catch (e) {
        console.error('dm-contacts-search-error:', e);
      }
    }, 300);
  });
}

function attachSSEListener() {
  if (window.ibSSEConnection) {
    return;
  }

  const ibUID = getCurrentIBUID();
  if (Number.isNaN(ibUID)) {
    return;
  }

  window.ibSSEConnection = new EventSource('/v1/events');

  window.ibSSEConnection.onmessage = (event) => {
    try {
      const data = JSON.parse(event.data);
      if (data.event_type === 'dm') {
        showToast(data.message, 'toast-dm');
        updateUnreadDMCount();
      } else if (data.event_type === 'reinforcement') {
        showToast(data.message, 'toast-reinforcement');
      } else {
        showToast(data.message, '');
      }
    } catch (error) {
      console.error('Error parsing SSE event:', error);
    }
  };

  window.ibSSEConnection.onerror = (error) => {
    console.error('SSE connection error', error);
  };
}

function showToast(message, className) {
  let container = document.getElementById('toast-container');
  if (!container) {
    container = document.createElement('div');
    container.id = 'toast-container';
    document.body.appendChild(container);
  }

  const toast = document.createElement('div');
  toast.className = `toast ${className}`;
  toast.innerHTML = `<span>${escapeHTML(message)}</span>`;

  container.appendChild(toast);

  setTimeout(() => {
    toast.classList.add('toast-fade-out');
    toast.addEventListener('animationend', () => {
      toast.remove();
    });
  }, 5000);
}

function attachPinPostEventListener() {
  const pinLinks = document.querySelectorAll('.pin-post-link');

  pinLinks.forEach((link) => {
    if (link.dataset.pinBound === '1') return;
    link.dataset.pinBound = '1';

    link.addEventListener('click', async (event) => {
      event.preventDefault();

      const postDiv = link.closest('.post');
      const pid = postDiv?.getAttribute('data-postid');

      let ibUID = getCurrentIBUID();
      if (Number.isNaN(ibUID)) {
        ibUID = Number(document.querySelector('input[name="ibuid"]')?.value || document.querySelector('input[name="ib_uid"]')?.value);
      }

      const deleteForm = postDiv?.querySelector('.delete-post-form');
      let ibUser = deleteForm?.querySelector('input[name="ib_user"]')?.value;
      if (!ibUser) {
        ibUser = document.querySelector('input[name="ib_user"]')?.value || document.querySelector('input[name="ibuser"]')?.value || "";
      }

      if (!pid || Number.isNaN(ibUID)) {
        console.error("Missing pid or ibUID");
        return;
      }

      try {
        const response = await fetch('/v1/pinpost', {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            'Accept': 'application/json',
            'ib-uid': String(ibUID)
          },
          body: JSON.stringify({ ib_uid: ibUID, ib_user: ibUser, pid: pid })
        });

        const data = await response.json();
        if (data.success === true) {
          const url = new URL(window.location.href);
          url.searchParams.set("t", Date.now());
          window.location.href = url.toString();
        } else {
          console.error("Failed to pin post: ", data.message);
        }
      } catch (error) {
        console.error("Error pinning post: ", error);
      }
    });
  });
}

async function renderGithubCard(card) {
  if (card.dataset.rendered) return;
  card.dataset.rendered = "true";

  const repoStr = card.getAttribute('data-repo');
  if (!repoStr) return;

  const [owner, repo] = repoStr.split('/');
  if (!owner || !repo) return;

  try {
    const response = await fetch(`/v1/github/repo?owner=${encodeURIComponent(owner)}&repo=${encodeURIComponent(repo)}`);
    if (!response.ok) {
      throw new Error("Failed to fetch repo");
    }

    const data = await response.json();

    const starIcon = `<svg aria-hidden="true" height="16" viewBox="0 0 16 16" version="1.1" width="16" data-view-component="true" style="fill: currentColor;"><path fill-rule="evenodd" d="M8 .25a.75.75 0 01.673.418l1.882 3.815 4.21.612a.75.75 0 01.416 1.279l-3.046 2.97.719 4.192a.75.75 0 01-1.088.791L8 12.347l-3.766 1.98a.75.75 0 01-1.088-.79l.72-4.194L.818 6.374a.75.75 0 01.416-1.28l4.21-.611L7.327.668A.75.75 0 018 .25zm0 2.445L6.615 5.5a.75.75 0 01-.564.41l-3.097.45 2.24 2.184a.75.75 0 01.216.664l-.528 3.084 2.769-1.456a.75.75 0 01.698 0l2.77 1.456-.53-3.084a.75.75 0 01.216-.664l2.24-2.183-3.096-.45a.75.75 0 01-.564-.41L8 2.694v.001z"></path></svg>`;
    const forkIcon = `<svg aria-hidden="true" height="16" viewBox="0 0 16 16" version="1.1" width="16" data-view-component="true" style="fill: currentColor;"><path fill-rule="evenodd" d="M5 3.25a.75.75 0 11-1.5 0 .75.75 0 011.5 0zm0 2.122a2.25 2.25 0 10-1.5 0v.878A2.25 2.25 0 005.75 8.5h1.5v2.128a2.251 2.251 0 101.5 0V8.5h1.5a2.25 2.25 0 002.25-2.25v-.878a2.25 2.25 0 10-1.5 0v.878a.75.75 0 01-.75.75h-4.5A.75.75 0 015 6.25v-.878zm3.75 7.378a.75.75 0 11-1.5 0 .75.75 0 011.5 0zm3-8.75a.75.75 0 100-1.5.75.75 0 000 1.5z"></path></svg>`;

    let languageColor = "#8b949e";
    if (data.language === "Rust") languageColor = "#dea584";
    if (data.language === "JavaScript") languageColor = "#f1e05a";
    if (data.language === "TypeScript") languageColor = "#3178c6";
    if (data.language === "Python") languageColor = "#3572A5";
    if (data.language === "Go") languageColor = "#00ADD8";

    const langDot = data.language ? `<span style="display:inline-block; width:10px; height:10px; border-radius:50%; background-color:${languageColor}; margin-right:4px;"></span>${data.language}` : '';

    card.innerHTML = `
      <div class="github-repo-card-header">
        <img src="${data.owner_avatar_url}" class="github-repo-card-avatar" alt="owner avatar">
        <a href="https://github.com/${repoStr}" target="_blank" rel="noopener" class="github-repo-card-title">${repoStr}</a>
      </div>
      <p class="github-repo-card-description">${data.description || 'No description provided.'}</p>
      <div class="github-repo-card-stats">
        ${data.language ? `<div class="github-repo-card-stat">${langDot}</div>` : ''}
        <div class="github-repo-card-stat">${starIcon} ${data.stargazers_count}</div>
        <div class="github-repo-card-stat">${forkIcon} ${data.forks_count}</div>
      </div>
    `;
  } catch (e) {
    console.error(e);
    card.innerHTML = `<a href="https://github.com/${repoStr}" target="_blank" rel="noopener" class="github-repo-card-title">${repoStr}</a>`;
  }
}

function attachRichPreviewsEventListener() {
  document.querySelectorAll('.github-repo-card').forEach(renderGithubCard);
  document.querySelectorAll('.generic-link-preview').forEach(renderGenericLinkPreview);
  document.querySelectorAll('.youtube-rich-preview').forEach(renderYoutubeRichPreview);

  if (window.richPreviewObserver) {
    window.richPreviewObserver.disconnect();
  }

  window.richPreviewObserver = new MutationObserver((mutations) => {
    mutations.forEach((mutation) => {
      mutation.addedNodes.forEach((node) => {
        if (node.nodeType === 1) {
          if (node.classList && node.classList.contains('github-repo-card')) {
            renderGithubCard(node);
          }
          if (node.classList && node.classList.contains('generic-link-preview')) {
            renderGenericLinkPreview(node);
          }
          if (node.classList && node.classList.contains('youtube-rich-preview')) {
            renderYoutubeRichPreview(node);
          }
          node.querySelectorAll('.github-repo-card').forEach(renderGithubCard);
          node.querySelectorAll('.generic-link-preview').forEach(renderGenericLinkPreview);
          node.querySelectorAll('.youtube-rich-preview').forEach(renderYoutubeRichPreview);
        }
      });
    });
  });

  window.richPreviewObserver.observe(document.body, { childList: true, subtree: true });
}

async function renderYoutubeRichPreview(element) {
  if (element.hasAttribute('data-rendered')) return;
  element.setAttribute('data-rendered', 'true');
  const url = element.getAttribute('data-url');
  if (!url) return;

  try {
    const res = await fetch(`/v1/og_preview?url=${encodeURIComponent(url)}`);
    if (!res.ok) return;
    const data = await res.json();
    if (!data.success) return;

    const metaContainer = element.querySelector('.youtube-meta-container');
    if (metaContainer) {
      let html = '';
      if (data.title) {
        html += `<h4 class="generic-link-preview-title"><a href="${data.url}" target="_blank" rel="noopener" style="color: inherit; text-decoration: none;">${data.title}</a></h4>`;
      }
      if (data.description) {
        html += `<p class="generic-link-preview-desc">${data.description}</p>`;
      }
      try {
        const urlObj = new URL(data.url);
        html += `<span class="generic-link-preview-domain">${urlObj.hostname}</span>`;
      } catch (e) {}
      
      metaContainer.innerHTML = html;
      metaContainer.style.display = 'flex';
    }
  } catch (e) {
    console.error('YouTube preview error:', e);
  }
}

async function renderGenericLinkPreview(element) {
  if (element.hasAttribute('data-rendered')) return;
  element.setAttribute('data-rendered', 'true');
  const url = element.getAttribute('data-url');
  if (!url) return;

  try {
    const res = await fetch(`/v1/og_preview?url=${encodeURIComponent(url)}`);
    if (!res.ok) return;
    const data = await res.json();
    if (!data.success) return;

    let html = `<a href="${data.url}" target="_blank" rel="noopener" class="generic-link-preview-card">`;
    if (data.image) {
      html += `<img src="${data.image}" class="generic-link-preview-image" alt="Preview Image" onerror="this.style.display='none'">`;
    }
    html += `<div class="generic-link-preview-content">`;
    if (data.title) {
      html += `<h4 class="generic-link-preview-title">${data.title}</h4>`;
    }
    if (data.description) {
      html += `<p class="generic-link-preview-desc">${data.description}</p>`;
    }
    try {
      const urlObj = new URL(data.url);
      html += `<span class="generic-link-preview-domain">${urlObj.hostname}</span>`;
    } catch (e) { }
    html += `</div></a>`;

    element.innerHTML = html;
  } catch (e) {
    console.error('OG preview error:', e);
  }
}

async function acceptProjectInvite(projectId) {
  const ibUID = getCurrentIBUID();
  const ibUserField = document.querySelector('input[name="ib_user"]');
  const ibUser = ibUserField ? ibUserField.value : '';
  
  if (!projectId || Number.isNaN(ibUID)) return;

  try {
    const response = await fetch('/v1/project/invite/accept', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/x-www-form-urlencoded',
        'ib-uid': String(ibUID),
      },
      body: new URLSearchParams({ 
        project_id: projectId,
        ib_uid: String(ibUID),
        ib_user: ibUser 
      }),
    });
    
    if (!response.ok) {
      const errText = await response.text();
      alert('Server Error (' + response.status + '): ' + errText);
      return;
    }

    const data = await response.json();
    if (data.success) {
      alert('Project invite accepted!');
      window.location.reload();
    } else {
      alert('Failed to accept invite: ' + (data.message || 'Unknown error'));
    }
  } catch (error) {
    console.error('accept-invite-error:', error);
    alert('An error occurred while accepting the invite: ' + error.message);
  }
}

window.submitPollVote = async function(postid, optionIndex) {
  const ibUID = getCurrentIBUID();
  if (Number.isNaN(ibUID)) {
    alert("You must be logged in to vote.");
    return;
  }

  try {
    const response = await fetch('/v1/poll/vote', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Accept': 'application/json',
        'ib-uid': String(ibUID)
      },
      body: JSON.stringify({
        postid: postid,
        option_index: optionIndex
      })
    });

    const data = await response.json();
    if (data.success && data.poll) {
      const container = document.getElementById(`poll-container-${postid}`);
      if (container) {
        let optionsHtml = '';
        data.poll.options.forEach((option, idx) => {
          const optIndex = idx + 1;
          const selectedClass = data.poll.user_vote_index === optIndex ? ' poll-option-selected' : '';
          optionsHtml += `
            <div class="poll-option${selectedClass}" onclick="submitPollVote('${postid}', ${optIndex})">
              <div class="poll-option-fill" style="width: ${option.percentage}%"></div>
              <div class="poll-option-content">
                <span class="poll-option-text">${escapeHTML(option.text)}</span>
                <span class="poll-option-percent">${Math.round(option.percentage)}%</span>
              </div>
            </div>
          `;
        });
        optionsHtml += `<div class="poll-total-votes">${data.poll.total_votes} votes</div>`;
        container.innerHTML = optionsHtml;
      }
    } else {
      alert(data.message || "Failed to submit vote.");
    }
  } catch (error) {
    console.error('Error submitting vote:', error);
    alert("An error occurred while voting.");
  }
};

// --- Post-Quantum E2EE Key Management & DM Helpers ---

async function parseJsonResponse(resp) {
  const text = await resp.text();
  try {
    return JSON.parse(text);
  } catch (_err) {
    const snippet = text.trim().slice(0, 160);
    throw new Error(`HTTP ${resp.status}: ${snippet || resp.statusText || 'Invalid JSON response'}`);
  }
}

async function getE2eeWasm() {
  if (window.__ibE2eeWasm) {
    return window.__ibE2eeWasm;
  }
  const mod = await import('/wasm/is_by_e2ee_wasm.js');
  await mod.default('/wasm/is_by_e2ee_wasm_bg.wasm');
  window.__ibE2eeWasm = mod;
  return mod;
}

function openE2eeKeyDB() {
  return new Promise((resolve, reject) => {
    const request = window.indexedDB.open('is_by_e2ee_keys', 1);
    request.onupgradeneeded = () => {
      const db = request.result;
      if (!db.objectStoreNames.contains('keys')) {
        db.createObjectStore('keys', { keyPath: 'uid' });
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function getLocalPqKey(uid) {
  if (!uid || Number.isNaN(uid) || !window.indexedDB) {
    return null;
  }
  const db = await openE2eeKeyDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('keys', 'readonly');
    const req = tx.objectStore('keys').get(Number(uid));
    req.onsuccess = () => resolve(req.result || null);
    req.onerror = () => reject(req.error);
  });
}

async function saveLocalPqKey(uid, record) {
  const db = await openE2eeKeyDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('keys', 'readwrite');
    const req = tx.objectStore('keys').put({ ...record, uid: Number(uid) });
    req.onsuccess = () => resolve();
    req.onerror = () => reject(req.error);
  });
}

function renderDmUrlPreview(url, labelText) {
  let parsed;
  try {
    parsed = new URL(url);
  } catch (_e) {
    return escapeHTML(labelText || url);
  }

  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    return escapeHTML(labelText || url);
  }

  const host = parsed.hostname.toLowerCase();
  if ((host === 'is-by.pro' || host === 'www.is-by.pro') && parsed.pathname === '/v1/showpost' && parsed.search.length > 1) {
    const queryString = parsed.search.slice(1);
    return `<div class="isby-preview-wrapper" style="width:100%; margin: 10px 0;"><iframe src="/v1/embedpost?${escapeHTML(queryString)}" style="width: 100%; border: 1px solid #3F3F3F; border-radius: 8px; min-height: 250px; max-height: 500px; overflow-y: auto;" scrolling="yes"></iframe></div>`;
  }

  const ytMatch = url.match(/(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/shorts\/)([\w-]{11})/);
  if (ytMatch) {
    const videoId = ytMatch[1];
    return `<span class="youtube-rich-preview generic-link-preview-card" data-url="${escapeHTML(url)}" style="margin: 10px 0; display: flex; flex-direction: column;"><span style="width:100%; position: relative; overflow: hidden; padding-bottom: 56.25%; height: 0; display: block;"><iframe src="https://www.youtube-nocookie.com/embed/${escapeHTML(videoId)}" title="YouTube video player" allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share" allowfullscreen width="100%" height="100%" style="border:0; position:absolute; top:0; left:0; width:100%; height:100%;"></iframe></span><span class="youtube-meta-container generic-link-preview-content" style="display: none;"></span></span>`;
  }

  if (host === 'github.com') {
    const parts = parsed.pathname.split('/').filter(Boolean);
    if (parts.length === 2) {
      return `<span class="github-repo-card" data-repo="${escapeHTML(parts[0] + '/' + parts[1])}"></span>`;
    }
  }

  const labelHtml = escapeHTML(labelText || url);
  const escapedUrl = escapeHTML(url);
  return `<a href="${escapedUrl}" target="_blank" rel="noopener noreferrer">${labelHtml}</a><span class="generic-link-preview" data-url="${escapedUrl}"></span>`;
}

function renderSafePlainSegment(text) {
  let html = escapeHTML(text);
  html = html.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  html = html.replace(/\n/g, '<br>');
  return html;
}

function renderSafeDMText(plaintext) {
  const tokenRegex = /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<]+)/g;
  let result = '';
  let lastIndex = 0;
  let match;

  while ((match = tokenRegex.exec(plaintext)) !== null) {
    if (match.index > lastIndex) {
      result += renderSafePlainSegment(plaintext.slice(lastIndex, match.index));
    }

    if (match[1] && match[2]) {
      result += renderDmUrlPreview(match[2], match[1]);
    } else if (match[3]) {
      const rawUrl = match[3];
      const trimmedUrl = rawUrl.replace(/[.,!?;:)]+$/, '');
      const trailing = rawUrl.slice(trimmedUrl.length);
      result += renderDmUrlPreview(trimmedUrl, null) + renderSafePlainSegment(trailing);
    }
    lastIndex = tokenRegex.lastIndex;
  }

  if (lastIndex < plaintext.length) {
    result += renderSafePlainSegment(plaintext.slice(lastIndex));
  }

  return result;
}

function showE2eePassphraseModal(mode, serverKeyInfo) {
  return new Promise((resolve) => {
    const existing = document.getElementById('e2ee-key-modal');
    if (existing) existing.remove();

    const isSetup = mode === 'setup';
    const modal = document.createElement('div');
    modal.id = 'e2ee-key-modal';
    modal.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,0.78);z-index:99999;display:flex;align-items:center;justify-content:center;padding:16px;';

    modal.innerHTML = `
      <div style="background:#111;color:#eee;border:1px solid #444;border-radius:8px;max-width:440px;width:100%;padding:20px;font-family:inherit;">
        <h3 style="margin-top:0;">${isSetup ? 'Set Up Post-Quantum DM Encryption' : 'Unlock Post-Quantum DM Key'}</h3>
        <p style="font-size:0.9em;line-height:1.4;color:#ccc;">
          ${isSetup
            ? 'Create a recovery passphrase to protect your ML-KEM-768 private key backup. Your server never sees this passphrase or your unencrypted private key—if forgotten, old encrypted DMs cannot be recovered.'
            : 'Enter your recovery passphrase to decrypt and restore your ML-KEM-768 DM key on this browser.'}
        </p>
        <form id="e2ee-passphrase-form">
          <input type="password" id="e2ee-pass-input" placeholder="Recovery passphrase" required minlength="6"
            style="width:100%;box-sizing:border-box;padding:8px;margin:8px 0;background:#1e1e1e;color:#fff;border:1px solid #555;border-radius:4px;">
          ${isSetup ? `<input type="password" id="e2ee-pass-confirm" placeholder="Confirm passphrase" required minlength="6"
            style="width:100%;box-sizing:border-box;padding:8px;margin:8px 0;background:#1e1e1e;color:#fff;border:1px solid #555;border-radius:4px;">` : ''}
          <div id="e2ee-modal-error" style="color:#ff5555;font-size:0.85em;min-height:18px;margin-bottom:8px;"></div>
          <div style="display:flex;gap:10px;justify-content:flex-end;">
            <button type="button" id="e2ee-modal-cancel" style="padding:8px 14px;background:#333;color:#ddd;border:1px solid #555;border-radius:4px;cursor:pointer;">Later</button>
            <button type="submit" id="e2ee-modal-submit" style="padding:8px 14px;background:#2a7;color:#fff;border:none;border-radius:4px;cursor:pointer;">${isSetup ? 'Generate & Save Keys' : 'Unlock Keys'}</button>
          </div>
        </form>
      </div>
    `;
    document.body.appendChild(modal);

    const form = modal.querySelector('#e2ee-passphrase-form');
    const passInput = modal.querySelector('#e2ee-pass-input');
    const confirmInput = modal.querySelector('#e2ee-pass-confirm');
    const errNode = modal.querySelector('#e2ee-modal-error');
    const cancelBtn = modal.querySelector('#e2ee-modal-cancel');
    const submitBtn = modal.querySelector('#e2ee-modal-submit');

    passInput.focus();

    cancelBtn.addEventListener('click', () => {
      modal.remove();
      resolve(null);
    });

    form.addEventListener('submit', async (ev) => {
      ev.preventDefault();
      errNode.textContent = '';
      const pass = passInput.value;
      if (isSetup && pass !== confirmInput.value) {
        errNode.textContent = 'Passphrases do not match.';
        return;
      }

      submitBtn.disabled = true;
      submitBtn.textContent = isSetup ? 'Generating ML-KEM-768...' : 'Unlocking...';

      try {
        const wasm = await getE2eeWasm();
        if (isSetup) {
          const generatedJson = wasm.generate_keypair_with_backup(pass);
          const generated = JSON.parse(generatedJson);
          const resp = await fetch('/v1/keys/setup', {
            method: 'POST',
            headers: {
              'Content-Type': 'application/json',
              'Accept': 'application/json',
            },
            body: JSON.stringify({
              public_key_b64: generated.public_key_b64,
              encrypted_private_key_b64: generated.encrypted_private_key_b64,
              kdf_salt_b64: generated.kdf_salt_b64,
              kdf_params: generated.kdf_params,
              private_key_nonce_b64: generated.private_key_nonce_b64,
            }),
          });
          const data = await parseJsonResponse(resp);
          if (!data.success || !data.key_id) {
            throw new Error(data.message || 'Failed to save public key');
          }
          modal.remove();
          resolve({
            key_id: data.key_id,
            public_key_b64: generated.public_key_b64,
            private_seed_b64: generated.private_seed_b64,
          });
        } else {
          const unwrappedJson = wasm.unwrap_private_key_backup(
            pass,
            serverKeyInfo.encrypted_private_key_b64,
            serverKeyInfo.kdf_salt_b64,
            serverKeyInfo.kdf_params,
            serverKeyInfo.private_key_nonce_b64,
            serverKeyInfo.public_key_b64
          );
          const unwrapped = JSON.parse(unwrappedJson);
          modal.remove();
          resolve({
            key_id: serverKeyInfo.key_id,
            public_key_b64: unwrapped.public_key_b64,
            private_seed_b64: unwrapped.private_seed_b64,
          });
        }
      } catch (err) {
        errNode.textContent = String(err.message || err);
        submitBtn.disabled = false;
        submitBtn.textContent = isSetup ? 'Generate & Save Keys' : 'Unlock Keys';
      }
    });
  });
}

async function ensureLocalE2eeKey(options = {}) {
  const { interactive = false, autoOnlyOnce = false } = options;
  if (window.__ibE2eeKeyInitPromise) {
    return window.__ibE2eeKeyInitPromise;
  }

  const run = async () => {
    let meResp;
    try {
      meResp = await fetch('/v1/keys/me', {
        method: 'GET',
        cache: 'no-store',
        headers: { 'Accept': 'application/json' },
      });
    } catch (_e) {
      return null;
    }

    if (meResp.status === 401 || !meResp.ok) {
      return null;
    }

    const meData = await parseJsonResponse(meResp);
    if (!meData.success) {
      return null;
    }

    const ibUID = getCurrentIBUID();
    const uidKey = !Number.isNaN(ibUID) ? ibUID : 0;
    const localKey = uidKey ? await getLocalPqKey(uidKey) : null;

    if (meData.has_key && localKey && localKey.key_id === meData.key_id && localKey.private_seed_b64) {
      return localKey;
    }

    if (!interactive) {
      return null;
    }
    if (autoOnlyOnce && window.__ibE2eePromptedOnce) {
      return null;
    }
    if (autoOnlyOnce) {
      window.__ibE2eePromptedOnce = true;
    }

    const mode = meData.has_key ? 'unlock' : 'setup';
    if (mode === 'unlock' && (!meData.encrypted_private_key_b64 || !meData.kdf_salt_b64 || !meData.private_key_nonce_b64)) {
      return null;
    }

    const resolved = await showE2eePassphraseModal(mode, meData);
    if (resolved && uidKey) {
      await saveLocalPqKey(uidKey, resolved);
    }
    return resolved;
  };

  window.__ibE2eeKeyInitPromise = run().finally(() => {
    window.__ibE2eeKeyInitPromise = null;
  });
  return window.__ibE2eeKeyInitPromise;
}

function attachE2EEKeyInitializer() {
  const ibUID = getCurrentIBUID();
  if (Number.isNaN(ibUID)) {
    return;
  }
  ensureLocalE2eeKey({ interactive: true, autoOnlyOnce: true }).catch((err) => {
    console.error('e2ee-key-init-error:', err);
  });
}
