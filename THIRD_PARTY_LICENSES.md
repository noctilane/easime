# Third-party licenses

The Rust libraries in the published programs and their license texts are in
[THIRD_PARTY_CRATES.md](THIRD_PARTY_CRATES.md). This file covers everything else.

## input-method-unstable-v1.xml

- File: `crates/frontend-wayland/protocols/input-method-unstable-v1.xml`
- Source: Wayland/Weston `input-method-unstable-v1` protocol (copy obtained from
  https://github.com/pop-os/wayland-protocols, `unstable/input-method/`)
- License: MIT-style, reproduced below.

```
Copyright © 2012, 2013 Intel Corporation

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Mozc OSS dictionary (kana to kanji conversion data)

- Files: `data/mozc/LICENSE`, `data/mozc/dictionary_oss-README.txt` (verbatim copies from Mozc)
- Source: https://github.com/google/mozc, directory `src/data/dictionary_oss/`,
  files `dictionary00.txt` ... `dictionary09.txt`
- Pinned commit: `c4ed4683fb400b240e81d0a3895d024e3e21325e` (2026-11-03). The data is **not**
  stored in this repository. `scripts/fetch-mozc-dictionary.sh` downloads exactly these files and
  refuses to continue unless their SHA-256 checksums match; release packages ship the
  converted binary dictionary `/usr/share/easime/dictionary/mozc.bin` built from them with
  `crates/easime-dict-tool`. The Windows installer installs the same file as
  `dictionary\mozc.bin` in its install folder, with verbatim copies of the two files above
  (`dictionary\mozc-LICENSE.txt`, `dictionary\mozc-dictionary_oss-README.txt`).
- Not used: `connection_single_column.txt`, `id.def`, `aux_dictionary.tsv`, the evaluation and
  filter files, and `src/data/dictionary_manual/`.
- The small test fixture `crates/easime-dict-tool/tests/fixtures/mozc-sample.txt` consists of a
  few lines of this data and is covered by the same notices.

Mozc's own `LICENSE` file has three parts, all of which apply to the dictionary (the second and
third are marked `Files: src/data/dictionary*`). Mozc's `src/data/dictionary_oss/README.txt` says
the OSS dictionary is "basically the same as that of IPAdic" (mecab-ipadic-2.7.0-20070801), is
enriched with the Okinawa Dictionary, plus entries added by Google (extra adjectives and verbs,
katakana words collected from Web text, compound words) which are covered by Mozc's BSD-3-Clause
license.

| Part | Applies to | Redistribution inside a MIT OR Apache-2.0 project's packages |
| --- | --- | --- |
| BSD-3-Clause, Google Inc. | Mozc code and Google-authored dictionary additions | Allowed. Binary redistribution must reproduce the copyright notice, conditions and disclaimer in the documentation; the name of Google or its contributors may not be used to endorse the product. |
| IPAdic / ICOT Free Software terms (NAIST) | Most dictionary entries | Allowed ("Use, reproduction, and distribution of this software is permitted"), for the original and for modified copies, provided that every copy includes the NAIST copyright notice and the paragraphs, including the ICOT "NO WARRANTY" section, and that distribution does not violate the laws of the countries involved. |
| Okinawa Dictionary | Named entities | Public domain; no restriction. |

None of these terms is copyleft or restricts the license of the rest of the project, so the
data can be shipped in packages of a MIT OR Apache-2.0 project as a separate data file that keeps
its own notices. What easime must do: (1) keep the three notices below with every package that
contains the converted dictionary (the `.deb` installs this file as
`/usr/share/doc/easime/THIRD_PARTY_LICENSES.md`, the `.rpm` as
`/usr/share/licenses/easime/THIRD_PARTY_LICENSES.md`, the Windows installer in its install
folder); (2) never use the name of Google for
endorsement. The converted file also embeds a short attribution text. This is a summary of the
license texts as the project understood them, not legal advice.

### Mozc license, part 1 (BSD-3-Clause)

```
Copyright 2010-2018, Google Inc.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
  * Redistributions in binary form must reproduce the above
    copyright notice, this list of conditions and the following disclaimer
    in the documentation and/or other materials provided with the
    distribution.
  * Neither the name of Google Inc. nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### Mozc license, part 2 (IPAdic and ICOT Free Software, applies to `src/data/dictionary*`)

```
Files: src/data/dictionary*

Copyright 2000, 2001, 2002, 2003 Nara Institute of Science
and Technology.  All Rights Reserved.

Use, reproduction, and distribution of this software is permitted.
Any copy of this software, whether in its original form or modified,
must include both the above copyright notice and the following
paragraphs.

Nara Institute of Science and Technology (NAIST),
the copyright holders, disclaims all warranties with regard to this
software, including all implied warranties of merchantability and
fitness, in no event shall NAIST be liable for
any special, indirect or consequential damages or any damages
whatsoever resulting from loss of use, data or profits, whether in an
action of contract, negligence or other tortuous action, arising out
of or in connection with the use or performance of this software.

A large portion of the dictionary entries
originate from ICOT Free Software.  The following conditions for ICOT
Free Software applies to the current dictionary as well.

Each User may also freely distribute the Program, whether in its
original form or modified, to any third party or parties, PROVIDED
that the provisions of Section 3 ("NO WARRANTY") will ALWAYS appear
on, or be attached to, the Program, which is distributed substantially
in the same form as set out herein and that such intended
distribution, if actually made, will neither violate or otherwise
contravene any of the laws and regulations of the countries having
jurisdiction over the User or the intended distribution itself.

NO WARRANTY

The program was produced on an experimental basis in the course of the
research and development conducted during the project and is provided
to users as so produced on an experimental basis.  Accordingly, the
program is provided without any warranty whatsoever, whether express,
implied, statutory or otherwise.  The term "warranty" used herein
includes, but is not limited to, any warranty of the quality,
performance, merchantability and fitness for a particular purpose of
the program and the nonexistence of any infringement or violation of
any right of any third party.

Each user of the program will agree and understand, and be deemed to
have agreed and understood, that there is no warranty whatsoever for
the program and, accordingly, the entire risk arising from or
otherwise connected with the program is assumed by the user.

Therefore, neither ICOT, the copyright holder, or any other
organization that participated in or was otherwise related to the
development of the program and their respective officials, directors,
officers and other employees shall be held liable for any and all
damages, including, without limitation, general, special, incidental
and consequential damages, arising out of or otherwise in connection
with the use or inability to use the program or any product, material
or result produced or otherwise obtained by using the program,
regardless of whether they have been advised of, or otherwise had
knowledge of, the possibility of such damages at any time during the
project or thereafter.  Each user will be deemed to have agreed to the
foregoing by his or her commencement of use of the program.  The term
"use" as used herein includes, but is not limited to, the use,
modification, copying and distribution of the program and the
production of secondary products from the program.

In the case where the program, whether in its original form or
modified, was distributed or delivered to or received by a user from
any person, organization or entity other than ICOT, unless it makes or
grants independently of ICOT any specific warranty to the user in
writing, such person, organization or entity, will also be exempted
from and not be held liable to the user for any such damages as noted
above as far as the program is concerned.
```

### Mozc license, part 3 (Okinawa Dictionary, applies to `src/data/dictionary*`)

```
Files: src/data/dictionary*

Public Domain Dataです。使用・変更・配布に関しては一切の制限をつけません。
商品などに組み込むことも自由に行なってください。すでにいくつかの辞書には沖縄辞書が採用されています。
勝手ながら、沖縄辞書に寄贈された辞書も in the Public Domain' 扱いとさせていただきます。
```

### SHA-256 checksums of the pinned files

```
9e07ce292932c4fff327ed8cb06274c09acca556bd8bdf7c7ef1f6173eae3b61  dictionary00.txt
836fd5fd8399510de0d8ef7b33be913cca6bbaee7b712cc8045fba03f4c75a89  dictionary01.txt
93943858d0cfd092b849a78def6901eaf228177e1ac5663544e865a3a1e45a9e  dictionary02.txt
cb9f1b0b4a7550d682d86244a021cd17e0b15366328819e69135b5f183a1a24b  dictionary03.txt
9fdc4e3948d03463de13ab5782adffbc11dd06e934cb80138c5920029cd3d2f6  dictionary04.txt
199e3b0f050b691823ae7ba943090d437f51af6436b27c5f3dc69cafa12000e4  dictionary05.txt
b95b14f7770ae2a824bc8e9fad8b03c1bc45c504f93a36554b8b56daa0368d2a  dictionary06.txt
7f53649b529d4c8c495d3a8dd9c4d489dfe7696080f7423107ff01331174be48  dictionary07.txt
50a31bb5fc1646721b00be371a5695dffab1292bda143e1e59cc70cbbdd8643f  dictionary08.txt
4e5fcd4cbfbf11395166a37b506f547fc54d20edc0884f5184ecd3fc705f0d9a  dictionary09.txt
```

## Korean Hanja dictionary data

Source: `libhangul/libhangul`, `data/hanja/hanja.txt` and `data/hanja/mssymbol.txt`, commit `23d2cd9d10d516d523d60c562dbcc7ea08139a09`.

Only single-syllable rows from `hanja.txt` are bundled as `data/hanja/single-syllable.txt`, and `mssymbol.txt` is bundled verbatim as `data/hanja/mssymbol.txt` (18 compatibility consonants, 988 symbol entries); both are embedded in the Korean engine. Original order, values and annotations are retained. The data files carry the following BSD-3-Clause notice independently of the upstream code. No libhangul code is linked. See `data/hanja/README.md` for extraction and checksums.

```
Copyright (c) 2005,2006 Choe Hwanjin (hanja.txt)
Copyright (c) 2005-2014 Choe Hwanjin (mssymbol.txt)
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the author nor the names of its contributors
   may be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

## ext-data-control-v1.xml

- File: `crates/frontend-wayland/protocols/ext-data-control-v1.xml`
- Source: `https://gitlab.freedesktop.org/wayland/wayland-protocols`, tag `1.49`
  (commit `ee78491a237eaff9389a0ccf8680521d074407d3`), `staging/ext-data-control/`
  (SHA-256 `293deba5dfdb974fbcf8dcf891a30a51a36a8bba0047dc6bdf6a03194089b7fb`).
- License: MIT-style, reproduced verbatim below.

```
Copyright © 2018 Simon Ser
Copyright © 2019 Ivan Molodetskikh
Copyright © 2024 Neal Gompa

Permission to use, copy, modify, distribute, and sell this
software and its documentation for any purpose is hereby granted
without fee, provided that the above copyright notice appear in
all copies and that both that copyright notice and this permission
notice appear in supporting documentation, and that the name of
the copyright holders not be used in advertising or publicity
pertaining to distribution of the software without specific,
written prior permission.  The copyright holders make no
representations about the suitability of this software for any
purpose.  It is provided "as is" without express or implied
warranty.

THE COPYRIGHT HOLDERS DISCLAIM ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS, IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE LIABLE FOR ANY
SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```

## Pinyin word list of the Android Open Source Project (Chinese dictionaries)

- File: `data/aosp-pinyin/NOTICE` (verbatim copy)
- Source: the Android Open Source Project's `packages/inputmethods/PinyinIME`, file
  `jni/data/rawdict_utf16_65105_freq.txt`, taken from its mirror
  https://github.com/LineageOS/android_packages_inputmethods_PinyinIME at the pinned commit
  `1702573e564ed55257d7473b4e75edd19d53ad12`.
- License: Apache License 2.0, Copyright (c) 2009, The Android Open Source Project.
- The list is **not** stored in this repository. `scripts/fetch-chinese-dictionary.sh` downloads it
  and refuses to continue unless its SHA-256 checksum matches. Release packages ship two binary
  dictionaries made from it with `crates/easime-dict-tool`: `chinese-simplified.pinyin` and
  `chinese-traditional.pinyin`, in `/usr/share/easime/dictionary/` on Linux and in the `dictionary`
  folder next to the text service on Windows (with a copy of the notice).
- Changes made by easime: word frequencies became costs, the reading `ng` became `en`, lines whose
  reading is no pinyin syllable (`n`, for example) were left out, traditional forms were left out of the
  simplified dictionary, and the words of the traditional one were converted (next section).

## OpenCC (simplified to traditional Chinese)

- File: `data/opencc/LICENSE` (verbatim copy)
- Source: https://github.com/BYVoid/OpenCC, files `STCharacters.txt`, `STPhrases.txt` and
  `TWVariants.txt` of `data/dictionary/`, pinned commit `025f371dc76b598d77384fbdab90c937471844d8`.
- License: Apache License 2.0.
- Not stored in this repository and downloaded with a checksum, like the word list above. Used
  only while `chinese-traditional.pinyin` is made: that file contains words converted with these
  tables. Changes made by easime: 臺 is offered as 台 first, and a few characters take the form of
  their reading (朴 stays 朴 as the surname piao).

The Apache License 2.0, under which both are used:

```
Apache License
Version 2.0, January 2004
http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

"License" shall mean the terms and conditions for use, reproduction, and distribution as defined by Sections 1 through 9 of this document.

"Licensor" shall mean the copyright owner or entity authorized by the copyright owner that is granting the License.

"Legal Entity" shall mean the union of the acting entity and all other entities that control, are controlled by, or are under common control with that entity. For the purposes of this definition, "control" means (i) the power, direct or indirect, to cause the direction or management of such entity, whether by contract or otherwise, or (ii) ownership of fifty percent (50%) or more of the outstanding shares, or (iii) beneficial ownership of such entity.

"You" (or "Your") shall mean an individual or Legal Entity exercising permissions granted by this License.

"Source" form shall mean the preferred form for making modifications, including but not limited to software source code, documentation source, and configuration files.

"Object" form shall mean any form resulting from mechanical transformation or translation of a Source form, including but not limited to compiled object code, generated documentation, and conversions to other media types.

"Work" shall mean the work of authorship, whether in Source or Object form, made available under the License, as indicated by a copyright notice that is included in or attached to the work (an example is provided in the Appendix below).

"Derivative Works" shall mean any work, whether in Source or Object form, that is based on (or derived from) the Work and for which the editorial revisions, annotations, elaborations, or other modifications represent, as a whole, an original work of authorship. For the purposes of this License, Derivative Works shall not include works that remain separable from, or merely link (or bind by name) to the interfaces of, the Work and Derivative Works thereof.

"Contribution" shall mean any work of authorship, including the original version of the Work and any modifications or additions to that Work or Derivative Works thereof, that is intentionally submitted to Licensor for inclusion in the Work by the copyright owner or by an individual or Legal Entity authorized to submit on behalf of the copyright owner. For the purposes of this definition, "submitted" means any form of electronic, verbal, or written communication sent to the Licensor or its representatives, including but not limited to communication on electronic mailing lists, source code control systems, and issue tracking systems that are managed by, or on behalf of, the Licensor for the purpose of discussing and improving the Work, but excluding communication that is conspicuously marked or otherwise designated in writing by the copyright owner as "Not a Contribution."

"Contributor" shall mean Licensor and any individual or Legal Entity on behalf of whom a Contribution has been received by Licensor and subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable copyright license to reproduce, prepare Derivative Works of, publicly display, publicly perform, sublicense, and distribute the Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable (except as stated in this section) patent license to make, have made, use, offer to sell, sell, import, and otherwise transfer the Work, where such license applies only to those patent claims licensable by such Contributor that are necessarily infringed by their Contribution(s) alone or by combination of their Contribution(s) with the Work to which such Contribution(s) was submitted. If You institute patent litigation against any entity (including a cross-claim or counterclaim in a lawsuit) alleging that the Work or a Contribution incorporated within the Work constitutes direct or contributory patent infringement, then any patent licenses granted to You under this License for that Work shall terminate as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the Work or Derivative Works thereof in any medium, with or without modifications, and in Source or Object form, provided that You meet the following conditions:

   1. You must give any other recipients of the Work or Derivative Works a copy of this License; and

   2. You must cause any modified files to carry prominent notices stating that You changed the files; and

   3. You must retain, in the Source form of any Derivative Works that You distribute, all copyright, patent, trademark, and attribution notices from the Source form of the Work, excluding those notices that do not pertain to any part of the Derivative Works; and

   4. If the Work includes a "NOTICE" text file as part of its distribution, then any Derivative Works that You distribute must include a readable copy of the attribution notices contained within such NOTICE file, excluding those notices that do not pertain to any part of the Derivative Works, in at least one of the following places: within a NOTICE text file distributed as part of the Derivative Works; within the Source form or documentation, if provided along with the Derivative Works; or, within a display generated by the Derivative Works, if and wherever such third-party notices normally appear. The contents of the NOTICE file are for informational purposes only and do not modify the License. You may add Your own attribution notices within Derivative Works that You distribute, alongside or as an addendum to the NOTICE text from the Work, provided that such additional attribution notices cannot be construed as modifying the License.

You may add Your own copyright statement to Your modifications and may provide additional or different license terms and conditions for use, reproduction, or distribution of Your modifications, or for any such Derivative Works as a whole, provided Your use, reproduction, and distribution of the Work otherwise complies with the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise, any Contribution intentionally submitted for inclusion in the Work by You to the Licensor shall be under the terms and conditions of this License, without any additional terms or conditions. Notwithstanding the above, nothing herein shall supersede or modify the terms of any separate license agreement you may have executed with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade names, trademarks, service marks, or product names of the Licensor, except as required for reasonable and customary use in describing the origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or agreed to in writing, Licensor provides the Work (and each Contributor provides its Contributions) on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied, including, without limitation, any warranties or conditions of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A PARTICULAR PURPOSE. You are solely responsible for determining the appropriateness of using or redistributing the Work and assume any risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory, whether in tort (including negligence), contract, or otherwise, unless required by applicable law (such as deliberate and grossly negligent acts) or agreed to in writing, shall any Contributor be liable to You for damages, including any direct, indirect, special, incidental, or consequential damages of any character arising as a result of this License or out of the use or inability to use the Work (including but not limited to damages for loss of goodwill, work stoppage, computer failure or malfunction, or any and all other commercial damages or losses), even if such Contributor has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing the Work or Derivative Works thereof, You may choose to offer, and charge a fee for, acceptance of support, warranty, indemnity, or other liability obligations and/or rights consistent with this License. However, in accepting such obligations, You may act only on Your own behalf and on Your sole responsibility, not on behalf of any other Contributor, and only if You agree to indemnify, defend, and hold each Contributor harmless for any liability incurred by, or claims asserted against, such Contributor by reason of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS
```

## WiX Toolset (the Windows installer)

- `setup.exe` is WiX's own program (its bootstrapper engine and standard setup window) with easime's MSI
  attached, and the MSI's setup window (dialogs, standard texts and small helper DLL) comes from WiX's UI
  extension. Built with WiX 5.0.2, unmodified; nothing of it is stored in this repository.
- Source: https://github.com/wixtoolset/wix, tag `v5.0.2`.
- License: Microsoft Reciprocal License (MS-RL), reproduced below. It covers those files of WiX, not easime.

```
Copyright (c) .NET Foundation and contributors.
This software is released under the Microsoft Reciprocal License (MS-RL) (the "License"); you may not use the software except in compliance with the License.

The text of the Microsoft Reciprocal License (MS-RL) can be found online at:
 http://opensource.org/licenses/ms-rl


Microsoft Reciprocal License (MS-RL)

This license governs use of the accompanying software. If you use the software, you accept this license. If you do not accept the license, do not use the software.

1. Definitions
 The terms "reproduce," "reproduction," "derivative works," and "distribution" have the same meaning here as under U.S. copyright law.
 A "contribution" is the original software, or any additions or changes to the software.
 A "contributor" is any person that distributes its contribution under this license.
 "Licensed patents" are a contributor's patent claims that read directly on its contribution.

2. Grant of Rights
 (A) Copyright Grant- Subject to the terms of this license, including the license conditions and limitations in section 3, each contributor grants you a non-exclusive, worldwide, royalty-free copyright license to reproduce its contribution, prepare derivative works of its contribution, and distribute its contribution or any derivative works that you create.
 (B) Patent Grant- Subject to the terms of this license, including the license conditions and limitations in section 3, each contributor grants you a non-exclusive, worldwide, royalty-free license under its licensed patents to make, have made, use, sell, offer for sale, import, and/or otherwise dispose of its contribution in the software or derivative works of the contribution in the software.

3. Conditions and Limitations
 (A) Reciprocal Grants- For any file you distribute that contains code from the software (in source code or binary format), you must provide recipients the source code to that file along with a copy of this license, which license will govern that file. You may license other files that are entirely your own work and do not contain code from the software under any terms you choose.
 (B) No Trademark License- This license does not grant you rights to use any contributors' name, logo, or trademarks.
 (C) If you bring a patent claim against any contributor over patents that you claim are infringed by the software, your patent license from such contributor to the software ends automatically.
 (D) If you distribute any portion of the software, you must retain all copyright, patent, trademark, and attribution notices that are present in the software.
 (E) If you distribute any portion of the software in source code form, you may do so only under this license by including a complete copy of this license with your distribution. If you distribute any portion of the software in compiled or object code form, you may only do so under a license that complies with this license.
 (F) The software is licensed "as-is." You bear the risk of using it. The contributors give no express warranties, guarantees or conditions. You may have additional consumer rights under your local laws which this license cannot change. To the extent permitted under your local laws, the contributors exclude the implied warranties of merchantability, fitness for a particular purpose and non-infringement.
```
