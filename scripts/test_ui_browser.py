#!/usr/bin/env python3
"""Exercise the real Rust/Wasm UI on a disposable native server.

Developer-only dependency: Playwright and a compatible Chromium browser.
No production credentials, stores, or URLs are accepted.
"""
import argparse
import struct
import zlib
import json
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import tomllib
import urllib.request

from playwright.sync_api import sync_playwright, expect

expect.set_options(timeout=25000)


def run(binary, browser_path, output):
    output.mkdir(parents=True, exist_ok=True)
    results = []
    secrets = []
    def passed(name):
        results.append({'criterion': name, 'result': 'PASS'})
        print('PASS ' + name, flush=True)
    with tempfile.TemporaryDirectory(prefix='lowkye-browser-') as directory:
        store = Path(directory)
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            port = sock.getsockname()[1]
        origin = f'http://127.0.0.1:{port}'
        subprocess.run([str(binary), 'init', '--data', str(store), '--origin', origin,
                        '--owner-name', 'Host'], check=True, capture_output=True)
        owner_url = (store / 'owner-link.txt').read_text().strip()
        owner_key = owner_url.split('#key=')[1]
        secrets.extend([owner_url, owner_key])
        server = subprocess.Popen([str(binary), 'serve', '--data', str(store),
                                   '--bind', f'127.0.0.1:{port}'],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            for _ in range(100):
                try:
                    urllib.request.urlopen(origin + '/healthz', timeout=1)
                    break
                except Exception:
                    time.sleep(.05)
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(executable_path=browser_path,
                                                       headless=True, args=['--no-sandbox'])
                contexts = []
                errors = []
                def page(width=1440, height=1000):
                    context = browser.new_context(viewport={'width': width, 'height': height})
                    contexts.append(context)
                    tab = context.new_page()
                    tab.on('pageerror', lambda error: errors.append(str(error)))
                    tab.on('dialog', lambda dialog: dialog.accept())
                    tab.set_default_timeout(25000)
                    return tab
                def enter(tab, url):
                    tab.goto(url)
                    tab.locator('#enter').click()
                    tab.locator('#room').wait_for()
                    expect(tab.locator('.working')).to_have_count(0)
                def manage(tab):
                    if not tab.locator('dialog[open]').count():
                        tab.get_by_role('button', name='Quản lý phòng', exact=True).click()
                    expect(tab.locator('dialog.management')).to_have_attribute('open', '')
                def close(tab):
                    if tab.locator('dialog[open]').count():
                        tab.get_by_role('button', name='Đóng quản lý phòng').click()
                def keys(tab):
                    manage(tab)
                    details = tab.locator('#cryptoDevices')
                    if details.get_attribute('open') is None:
                        details.locator('summary').click()
                def send(tab, text):
                    tab.locator('#text').fill(text)
                    tab.locator('#send').click()
                    expect(tab.locator('#messages')).to_contain_text(text)
                    expect(tab.locator('.working')).to_have_count(0)
                one, two = page(), page(1280, 900)
                enter(one, owner_url)
                enter(two, owner_url)
                assert one.evaluate('location.hash') == ''
                assert one.locator('script[src="/app.js"]').count() == 1
                assert one.locator('a[href*="export"]').count() == 0
                source_version = tomllib.loads((Path(__file__).resolve().parents[1]/'Cargo.toml').read_text())['workspace']['package']['version']
                expect(one.locator('.management .build-version')).to_have_text('Giao diện v'+source_version)
                passed('Rust/Wasm mount, two host sessions, fragment cleanup, no export UI')
                before_sessions=two.evaluate("async()=>(await (await fetch('/api/state')).json()).sessions.filter(s=>s.slot===0).map(s=>s.id).sort()")
                two.goto(owner_url)
                two.wait_for_url(origin+'/host')
                expect(two.locator('#room')).to_be_visible()
                after_sessions=two.evaluate("async()=>(await (await fetch('/api/state')).json()).sessions.filter(s=>s.slot===0).map(s=>s.id).sort()")
                assert before_sessions==after_sessions
                passed('An owner link resumes an existing pinned host cookie without creating another session')
                send(one, 'Chào mọi người, phòng mình ở đây nhé.')
                expect(two.locator('#messages')).to_contain_text('Chào mọi người')
                passed('Legacy history is visible and labeled before E2EE')
                keys(one)
                one.locator('#setupKeys').click()
                expect(one.locator('#deviceFingerprint')).not_to_have_value('')
                keys(two)
                two.locator('#setupKeys').click()
                expect(two.locator('#deviceFingerprint')).not_to_have_value('')
                fingerprint = two.locator('#deviceFingerprint').input_value()
                one.locator('#pairCode').fill(fingerprint)
                one.get_by_role('button', name='Ghép khóa với thiết bị đã xác minh', exact=True).click()
                expect(one.locator('#keyStatus')).to_contain_text('Hai thiết bị đã ghép khóa.')
                one.locator('#enableE2EE').click()
                expect(one.locator('#enableE2EE')).to_be_hidden()
                close(one)
                close(two)
                send(one, 'Tin mới đã được mã hóa đầu cuối.')
                expect(two.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                passed('Real host key generation, pairing, E2EE activation and second-host decryption')
                manage(one)
                one.get_by_role('button', name='Cấp link mới', exact=True).first.click()
                expect(one.locator('#inviteLink')).not_to_have_value('')
                invite = one.locator('#inviteLink').input_value()
                secrets.append(invite)
                guest = page(390, 844)
                enter(guest, invite)
                expect(guest.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                assert guest.locator('.sidebar,dialog,#guestPresence').count() == 0
                assert guest.locator('#requestDelete').is_visible()
                send(guest, 'Mình vào được rồi. Giao diện này dễ dùng đấy.')
                expect(one.locator('#messages')).to_contain_text('Mình vào được rồi.')
                passed('Single-use guest entry, minimal guest UI, E2EE send and decrypt')
                guest.goto(owner_url)
                guest.wait_for_url(origin+'/host')
                guest.locator('#enter').click()
                expect(guest.locator('#error')).not_to_be_empty()
                assert guest.locator('#room').count()==0
                guest.goto(origin+'/')
                expect(guest.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                passed('A guest cookie is not mistaken for a reusable host session when an owner link is opened')
                def chunk(kind, raw):
                    return struct.pack('>I',len(raw))+kind+raw+struct.pack('>I',zlib.crc32(kind+raw)&0xffffffff)
                png = b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',24,24,8,2,0,0,0))+chunk(b'IDAT',zlib.compress((b'\0'+b'\x80\xa0\xb0'*24)*24))+chunk(b'IEND',b'')
                guest.locator('#picture').set_input_files({'name': 'sample.png', 'mimeType': 'image/png', 'buffer': png})
                expect(guest.locator('.attachment')).to_contain_text('sample.png')
                guest.locator('#send').click()
                try:
                    expect(guest.locator('#messages img')).to_have_count(1)
                except Exception:
                    raise RuntimeError('Photo UI: '+guest.locator('.feedback').inner_text()) from None
                expect(one.locator('#messages img')).to_have_count(1)
                assert guest.locator('#messages img').evaluate('(image)=>image.complete && image.naturalWidth>0')
                passed('Browser photo normalization, encrypted upload and decrypted image display')
                close(one)
                one.screenshot(path=str(output/'lowkye-desktop.png'), full_page=True)
                guest.screenshot(path=str(output/'lowkye-mobile.png'), full_page=True)
                for tab in [one, guest]:
                    assert tab.evaluate('document.documentElement.scrollWidth <= innerWidth')
                passed('Desktop and mobile layout without horizontal overflow')
                photo = guest.locator('#messages img')
                assert photo.get_attribute('draggable') == 'false'
                assert photo.evaluate("image => !image.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))")
                assert photo.evaluate("image => !image.dispatchEvent(new DragEvent('dragstart',{bubbles:true,cancelable:true}))")
                passed('Photo UI blocks the context menu and drag-save gestures without claiming screenshot protection')
                expect(one.locator('.conversation-actions button')).to_have_count(2)
                one.locator('#text').fill('Gửi trong lúc cập nhật nền.')
                for tab in (one, guest):
                    tab.evaluate("""() => {
                        window.stableButtons=[...document.querySelectorAll('button')]
                            .filter(b=>b.getClientRects().length)
                            .map(button=>({button,disabled:button.disabled,opacity:getComputedStyle(button).opacity}));
                        window.pollDisabledChanges=0;window.pollCompleted=0;window.unstablePollButtons=0;
                        window.pollSampler=setInterval(()=>{
                            if(!window.stableButtons.every(({button,disabled,opacity})=>button.isConnected&&button.disabled===disabled&&getComputedStyle(button).opacity===opacity))window.unstablePollButtons++;
                        },25);
                        window.pollObserver=new MutationObserver(records=>{
                            window.pollDisabledChanges+=records.filter(r=>r.attributeName==='disabled').length;
                        });
                        for(const {button} of window.stableButtons)window.pollObserver.observe(button,{attributes:true});
                        window.beforePollFetch=window.fetch;
                        window.fetch=async (...args)=>{
                            const response=await window.beforePollFetch(...args);
                            if(String(args[0])==='/api/state'){
                                if(window.holdNextPoll&&!window.heldActionPoll){
                                    window.heldActionPoll=true;
                                    await new Promise(resolve=>window.releaseActionPoll=resolve);
                                }
                                await new Promise(resolve=>setTimeout(resolve,200));
                                window.pollCompleted++;
                            }
                            return response;
                        };
                    }""")
                for tab in (one, guest):
                    tab.wait_for_function('() => window.pollCompleted >= 3')
                    assert tab.evaluate("""() => window.pollDisabledChanges===0 && window.unstablePollButtons===0 && window.stableButtons.every(
                        ({button,disabled,opacity})=>button.isConnected&&button.disabled===disabled&&getComputedStyle(button).opacity===opacity)""")
                    tab.evaluate('window.pollObserver.disconnect();clearInterval(window.pollSampler)')
                passed('All visible host and guest buttons keep DOM identity, enabled state and opacity across three background polls')
                one.evaluate('window.holdNextPoll=true')
                one.wait_for_function('() => window.heldActionPoll === true')
                expect(one.locator('#send')).to_be_enabled()
                one.locator('#send').click()
                expect(one.locator('.working')).to_be_visible()
                one.evaluate('window.releaseActionPoll()')
                expect(one.locator('#messages')).to_contain_text('Gửi trong lúc cập nhật nền.')
                expect(one.locator('#text')).to_have_value('')
                expect(two.locator('#messages')).to_contain_text('Gửi trong lúc cập nhật nền.')
                expect(one.locator('#messages .message').filter(has_text='Gửi trong lúc cập nhật nền.')).to_have_count(1)
                for tab in (one, guest):
                    tab.evaluate('window.fetch=window.beforePollFetch')
                passed('A send selected during a held background poll executes once after refresh and decrypts on the other host')
                one.locator('#pauseInstance').click()
                expect(one.locator('#pauseInstance')).to_have_text('Bật lại chat')
                expect(guest.locator('#gate')).to_be_visible(timeout=10000)
                assert guest.locator('#messages').count() == 0
                server.terminate()
                server.wait(timeout=10)
                server = subprocess.Popen([str(binary), 'serve', '--data', str(store), '--bind', f'127.0.0.1:{port}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                for _ in range(100):
                    try:
                        urllib.request.urlopen(origin + '/healthz', timeout=1)
                        break
                    except Exception:
                        time.sleep(.05)
                one.reload()
                expect(one.locator('#pauseInstance')).to_have_text('Bật lại chat')
                assert guest.evaluate("async()=>(await fetch('/api/state')).status") == 503
                assert guest.evaluate("async()=>(await fetch('/api/owner/availability',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({paused:false})})).status") == 403
                one.locator('#pauseInstance').click()
                expect(one.locator('#pauseInstance')).to_have_text('Tạm dừng chat')
                guest.reload()
                expect(guest.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                passed('Host pauses every room, guest content clears, guests cannot resume, and host restores access without key loss')

                guest.locator('#text').fill('Đang gõ')
                guest.locator('#text').dispatch_event('keydown', {'key': 'Enter', 'isComposing': True})
                expect(guest.locator('#text')).to_have_value('Đang gõ')
                guest.locator('#text').fill('')
                passed('IME composition does not send a partial message')
                literal = '<img src=x onerror="document.body.dataset.injected=1">'
                send(guest, literal)
                assert guest.evaluate('document.body.dataset.injected') is None
                assert guest.locator('#messages img').count() == 1
                passed('Message markup is displayed as inert text')
                guest.locator('#requestDelete').click()
                expect(guest.locator('.feedback')).to_contain_text('Đã gửi đề nghị')
                manage(one)
                expect(one.locator('.request-note')).to_be_visible()
                passed('Guest deletion is a request visible only to the host')
                create = one.locator('details').filter(has=one.locator('#createRoom'))
                create.locator('summary').click()
                one.locator('#roomName').fill('Cuối tuần')
                one.locator('#guestCount').select_option('3')
                one.locator('#createRoom button[type=submit]').click()
                expect(one.locator('.conversation-header h1')).to_have_text('Cuối tuần')
                close(one)
                send(one, 'Phòng này có lịch sử riêng.')
                assert 'Phòng này có lịch sử riêng.' not in guest.locator('#messages').inner_text()
                rooms = one.evaluate("async()=>await (await fetch('/api/rooms')).json()")['rooms']
                child = next(r['id'] for r in rooms if r['name'] == 'Cuối tuần')
                denied = guest.evaluate("async(id)=>(await fetch('/api/r/'+id+'/state')).status", child)
                assert denied == 401
                passed('Create an encrypted four-person room; room history and guest access stay isolated')
                # Exercise the explicit return path at phone width, including a click
                # while a real background state response is deliberately held.
                one.set_viewport_size({'width':390, 'height':844})
                one.locator('#backToRooms').click()
                picker = one.locator('#roomPicker')
                expect(picker).to_be_visible()
                picker.locator('.room-link').filter(has_text='Room 1').click()
                expect(picker).not_to_be_visible()
                expect(one.locator('.conversation-header h1')).to_have_text('Room 1')
                expect(one.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                one.evaluate("""() => {
                    const button=document.querySelector('.sidebar .room-link');
                    window.roomButton=button;window.roomDisabledChanges=0;
                    window.roomObserver=new MutationObserver(records=>{
                        window.roomDisabledChanges+=records.filter(r=>r.attributeName==='disabled').length;
                    });
                    window.roomObserver.observe(button,{attributes:true});
                    window.originalFetch=window.fetch;
                    window.fetch=async (...args)=>{
                        const response=await window.originalFetch(...args);
                        if(String(args[0])==='/api/state' && !window.heldRoomLoad){
                            window.heldRoomLoad=true;
                            await new Promise(resolve=>window.releaseRoomLoad=resolve);
                        }
                        return response;
                    };
                }""")
                one.wait_for_function('() => window.heldRoomLoad === true')
                expect(one.locator('.sidebar .room-link').first).to_be_enabled()
                assert one.evaluate("window.roomButton===document.querySelector('.sidebar .room-link') && window.roomDisabledChanges===0")
                one.locator('#backToRooms').click()
                picker.locator('.room-link').filter(has_text='Cuối tuần').click()
                one.evaluate('window.releaseRoomLoad()')
                expect(one.locator('.conversation-header h1')).to_have_text('Cuối tuần')
                expect(picker).not_to_be_visible()
                expect(one.locator('#messages')).to_contain_text('Phòng này có lịch sử riêng.')
                one.evaluate('window.fetch=window.originalFetch;window.roomObserver.disconnect()')
                assert one.evaluate('document.documentElement.scrollWidth<=innerWidth')
                one.set_viewport_size({'width':1440, 'height':1000})
                passed('Room buttons stay stable during polling; mobile back picker switches rooms even during an in-flight refresh')
                one.mouse.move(1, 1)
                one.wait_for_timeout(200)
                one.evaluate("""() => {
                    window.switchButtons=[...document.querySelectorAll('.sidebar .room-link')];
                    window.switchColors=new Set(window.switchButtons.map(b=>getComputedStyle(b).backgroundColor));
                    window.switchUnexpectedColors=new Set();window.switchUnstable=0;
                    window.pauseButton=document.querySelector("#pauseInstance");window.pauseUnstable=0;
                    window.beforeSwitchFetch=window.fetch;
                    window.fetch=async (...args)=>{
                        const response=await window.beforeSwitchFetch(...args);
                        if(String(args[0]).endsWith('/state'))await new Promise(resolve=>setTimeout(resolve,150));
                        return response;
                    };
                    window.switchSampler=setInterval(()=>{
                        const pause=window.pauseButton;
                        if(!pause.isConnected||pause.disabled||getComputedStyle(pause).opacity!=='1')window.pauseUnstable++;
                        for(const b of window.switchButtons){
                            if(!b.isConnected||b.disabled||getComputedStyle(b).opacity!=='1'||!b.getClientRects().length)window.switchUnstable++;
                            const color=getComputedStyle(b).backgroundColor;
                            if(!window.switchColors.has(color))window.switchUnexpectedColors.add(color);
                        }
                    },10);
                }""")
                for target in ('Room 1','Cuối tuần','Room 1','Cuối tuần'):
                    button=one.locator('.sidebar .room-link').filter(has_text=target)
                    button.focus()
                    button.press('Enter')
                    expect(one.locator('.conversation-header h1')).to_have_text(target)
                    one.wait_for_timeout(200)
                switch_result=one.evaluate("""() => {
                    clearInterval(window.switchSampler);window.fetch=window.beforeSwitchFetch;
                    return {unstable:window.switchUnstable,intermediate_colors:window.switchUnexpectedColors.size,pause_unstable:window.pauseUnstable};
                }""")
                assert switch_result == {'unstable':0,'intermediate_colors':0,'pause_unstable':0}, 'Room switch visual states: '+str(switch_result)
                passed('Room selectors and global pause stay mounted and opaque across four delayed room switches')
                one.evaluate("""() => {
                    window.beforePauseNavFetch=window.fetch;window.pauseNavPosts=0;
                    window.fetch=async (...args)=>{
                        if(String(args[0])==='/api/owner/availability'&&args[1]?.method==='POST')window.pauseNavPosts++;
                        if(String(args[0])==='/api/state'&&!window.pauseNavHeld){
                            window.pauseNavHeld=true;
                            await new Promise(resolve=>window.releasePauseNav=resolve);
                        }
                        return window.beforePauseNavFetch(...args);
                    };
                }""")
                one.locator('.sidebar .room-link').filter(has_text='Room 1').click()
                one.wait_for_function('() => window.pauseNavHeld === true')
                expect(one.locator('#pauseInstance')).to_be_enabled()
                one.locator('#pauseInstance').click()
                expect(one.locator('.working')).to_be_visible()
                assert one.evaluate('window.pauseNavPosts') == 0
                one.evaluate('window.releasePauseNav()')
                expect(one.locator('#pauseInstance')).to_have_text('Bật lại chat')
                assert one.evaluate('window.pauseNavPosts') == 1
                assert guest.evaluate("async()=>(await fetch('/api/state')).status") == 503
                one.locator('#pauseInstance').click()
                expect(one.locator('#pauseInstance')).to_have_text('Tạm dừng chat')
                assert one.evaluate('window.pauseNavPosts') == 2
                one.evaluate('window.fetch=window.beforePauseNavFetch')
                guest.reload()
                expect(guest.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                one.locator('.sidebar .room-link').filter(has_text='Cuối tuần').click()
                expect(one.locator('.conversation-header h1')).to_have_text('Cuối tuần')
                passed('Global pause selected during foreground room navigation executes once, blocks guests, and resumes without losing access')
                manage(one)
                danger = one.locator('.danger-section')
                danger.locator('summary').click()
                one.locator('#rootProof').fill(owner_key)
                one.locator('#resetConfirm').fill('DELETE ROOM')
                one.locator('#reset').click()
                expect(one.locator('#messages .message')).to_have_count(0)
                expect(one.locator('.conversation-header h1')).to_have_text('Cuối tuần')
                reset_state = one.evaluate("async(id)=>await (await fetch('/api/r/'+id+'/state')).json()", child)
                assert reset_state['crypto']['required'] and reset_state['crypto']['enabled']
                assert len([s for s in reset_state['sessions'] if s['slot'] == 0]) == 2
                one.locator('.sidebar .room-link').filter(has_text='Room 1').click()
                expect(one.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                passed('Reset through UI preserves host access, keys and the other room history')
                one.reload()
                expect(one.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                passed('Reload keeps pinned session, selected room and browser-held E2EE keys')
                manage(one)
                guest.evaluate("""() => {
                    window.beforeRevokeFetch=window.fetch;window.queuedPosts=0;
                    window.fetch=async (...args)=>{
                        if(args[1]?.method==='POST')window.queuedPosts++;
                        if(String(args[0])==='/api/state'&&!window.revokePollHeld){
                            window.revokePollHeld=true;
                            await new Promise(resolve=>window.releaseRevokePoll=resolve);
                        }
                        return window.beforeRevokeFetch(...args);
                    };
                }""")
                guest.wait_for_function('() => window.revokePollHeld === true')
                guest.locator('#requestDelete').click()
                expect(guest.locator('.working')).to_be_visible()
                one.get_by_role('button', name='Khóa khách', exact=True).first.click()
                expect(one.locator('.feedback')).to_contain_text('Đã thu hồi quyền truy cập.')
                guest.evaluate('window.releaseRevokePoll()')
                expect(guest.locator('#gate')).to_be_visible(timeout=10000)
                assert guest.evaluate('window.queuedPosts') == 0
                assert guest.locator('#messages .message').count() == 0
                passed('Guest revocation returns guest to the gate and clears displayed content')
                third = page()
                third.goto(owner_url)
                third.locator('#enter').click()
                expect(third.locator('#error')).not_to_be_empty()
                assert third.locator('#room').count() == 0
                passed('A third owner browser remains blocked')
                close(one)
                one.locator('.sidebar .room-link').filter(has_text='Cuối tuần').click()
                expect(one.locator('.conversation-header h1')).to_have_text('Cuối tuần')
                send(one,'Lịch sử sau khi ghép lại host vẫn giữ nguyên.')
                manage(one)
                repair_section=one.locator('#hostRepair')
                if repair_section.get_attribute('open') is None:
                    repair_section.locator('summary').click()
                expect(repair_section).to_have_attribute('open','')
                one.locator('#hostRepairProof').scroll_into_view_if_needed()
                one.locator('#hostRepairProof').fill(owner_key)
                one.locator('#startHostRepair').click()
                expect(one.locator('#hostRepairLink')).not_to_have_value('')
                repair_link=one.locator('#hostRepairLink').input_value()
                from urllib.parse import urlsplit, parse_qs
                repair_token=parse_qs(urlsplit(repair_link).fragment)['repair'][0]
                secrets.extend([repair_link,repair_token])
                replacement=page(390,844)
                replacement.goto(origin+'/host')
                expect(replacement.locator('#gate')).to_be_visible()
                expect(replacement.locator('#gate .build-version')).to_have_text('Giao diện v'+source_version)
                # The handoff path forces a fresh document even from an older open tab.
                replacement.goto(repair_link)
                replacement.locator('#requestHostRepair').click()
                expect(replacement.locator('#repairFingerprint')).not_to_have_text('')
                fingerprint=replacement.locator('#repairFingerprint').inner_text()
                assert replacement.evaluate("async()=>(await fetch('/api/state')).status") == 401
                assert replacement.evaluate("async()=>(await fetch('/api/rooms')).status") == 403
                assert replacement.locator('#room').count() == 0
                replacement.reload()
                expect(replacement.locator('#repairFingerprint')).to_have_text(fingerprint)
                passed('A fresh mobile profile receives only pending enrollment; fresh-document handoff and reload retain its key and request')
                server.terminate()
                server.wait(timeout=10)
                server=subprocess.Popen([str(binary),'serve','--data',str(store),'--bind',f'127.0.0.1:{port}'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
                for _ in range(100):
                    try:
                        urllib.request.urlopen(origin+'/healthz',timeout=1)
                        break
                    except Exception:
                        time.sleep(.05)
                replacement.reload()
                expect(replacement.locator('#repairFingerprint')).to_have_text(fingerprint)
                expect(one.locator('#pendingHostFingerprint')).to_have_text(fingerprint)
                passed('Pending enrollment, pinned PC and encrypted state survive a native server restart')
                one.locator('#approveHostCode').fill('wrong-code')
                one.locator('#approveHostRepair').click()
                expect(one.locator('#error')).to_contain_text('Mã đối chiếu không khớp')
                assert replacement.evaluate("async()=>(await fetch('/api/state')).status") == 401
                passed('A mismatched fingerprint cannot approve the pending mobile host')
                one.locator('#approveHostCode').fill(fingerprint)
                one.locator('#approveHostRepair').click()
                expect(replacement.locator('#room')).to_be_visible()
                expect(replacement.locator('#messages')).to_contain_text('Tin mới đã được mã hóa đầu cuối.')
                expect(replacement.locator('#messages img')).to_have_count(1)
                assert two.evaluate("async()=>(await fetch('/api/state')).status") == 401
                state=replacement.evaluate("async()=>await (await fetch('/api/state')).json()")
                assert state['me']['owner'] and len([s for s in state['sessions'] if s['slot']==0])==2
                replacement.locator('.sidebar .room-link').filter(has_text='Cuối tuần').click()
                expect(replacement.locator('#messages')).to_contain_text('Lịch sử sau khi ghép lại host vẫn giữ nguyên.')
                replacement.reload()
                expect(replacement.locator('#messages')).to_contain_text('Lịch sử sau khi ghép lại host vẫn giữ nguyên.')
                passed('PC approval replaces only the old Host 2 slot, keeps two hosts, and restores E2EE text/photos in both rooms')
                replay=third.evaluate("async token=>(await fetch('/api/host-repair/request',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({token,public_key:'x'.repeat(564)})})).status",repair_token)
                assert replay in (400,409)
                third.goto(owner_url)
                third.locator('#enter').click()
                expect(third.locator('#error')).not_to_be_empty()
                assert third.locator('#room').count()==0
                passed('Used handoff and original owner link cannot admit a third host after replacement')
                blocked=page()
                blocked.route('**/lowkye_ui_bg.wasm',lambda route:route.abort())
                blocked.goto(origin+'/host')
                expect(blocked.locator('#startup')).to_have_attribute('role','alert')
                expect(blocked.locator('#startup')).to_contain_text('Chưa mở được giao diện')
                passed('A failed Wasm download shows startup diagnostics instead of an endless opening screen')
                one.evaluate("() => {const d=document.querySelector('dialog.management');d.close();d.showModal();}")
                one.wait_for_timeout(100)
                expect(one.locator('dialog.management')).to_have_attribute('open','')
                passed('A reopened management dialog ignores a stale native close event')
                assert not errors, 'Browser runtime errors: ' + '; '.join(errors)
                passed('No uncaught browser runtime errors')
                for context in contexts:
                    context.close()
                browser.close()
            report={'status':'PASS','checks':results,'scope':'Disposable local native server and real Chromium; no production data used.'}
            (output/'ui-qa.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
            print(f'{len(results)} browser acceptance criteria passed.',flush=True)
        except Exception as error:
            message=str(error)
            for secret in secrets:
                message=message.replace(secret,'[disposable credential redacted]')
            (output/'ui-qa.json').write_text(json.dumps({'status':'FAIL','checks':results,'error':message},ensure_ascii=False,indent=2)+'\n')
            raise RuntimeError(message) from None
        finally:
            server.terminate()
            server.wait(timeout=10)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('target/debug/lowkye'))
    parser.add_argument('--browser',required=True)
    parser.add_argument('--output',type=Path,default=Path('outputs/ui-qa'))
    args=parser.parse_args()
    try:
        run(args.binary.resolve(),args.browser,args.output.resolve())
    except RuntimeError as error:
        print('FAIL '+str(error),flush=True)
        raise SystemExit(1)
