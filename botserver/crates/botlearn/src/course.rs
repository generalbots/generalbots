type Result<T> = std::result::Result<T, String>;
use chrono::Utc;
use uuid::Uuid;

use crate::models::*;
use crate::types::*;

pub struct CourseService;

impl CourseService {
    pub fn list_courses() -> Vec<Course> {
        vec![
            Course {
                id: Uuid::new_v4(),
                organization_id: None,
                title: "Integração de Novos Funcionários".to_string(),
                description: Some("Curso obrigatório de boas-vindas e cultura da empresa.".to_string()),
                category: "onboarding".to_string(),
                difficulty: "beginner".to_string(),
                duration_minutes: 30,
                thumbnail_url: None,
                is_mandatory: true,
                due_days: Some(14),
                is_published: true,
                created_by: None,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            },
            Course {
                id: Uuid::new_v4(),
                organization_id: None,
                title: "Segurança da Informação".to_string(),
                description: Some("Boas práticas de segurança e proteção de dados.".to_string()),
                category: "security".to_string(),
                difficulty: "beginner".to_string(),
                duration_minutes: 45,
                thumbnail_url: None,
                is_mandatory: true,
                due_days: Some(30),
                is_published: true,
                created_by: None,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            },
        ]
    }

    /// Authored outline for the built-in demo courses. A course created through
    /// the console has no outline yet, so it reports zero lessons instead of
    /// inventing positions the learner could not complete.
    pub fn course_lessons(course: &Course) -> Vec<LessonOutline> {
        let outline: &[(&str, &str, i32)] = match course.title.as_str() {
            "Integração de Novos Funcionários" => &[
                (
                    "Welcome and company culture",
                    "What the company does, how teams are organised and where to find the handbook.",
                    8,
                ),
                (
                    "Your first week",
                    "The people to meet, the accounts to request and the routines that make the first week predictable.",
                    10,
                ),
                (
                    "Tools and routines",
                    "How work is tracked, how to ask for time off and how to keep your calendar current.",
                    7,
                ),
                (
                    "Where to ask for help",
                    "The support channels for IT, people operations and your direct manager.",
                    5,
                ),
            ],
            "Segurança da Informação" => &[
                (
                    "Why information security matters",
                    "The data the company protects, the risks it faces and the part every employee plays.",
                    10,
                ),
                (
                    "Passwords and multi-factor sign-in",
                    "Create strong credentials, keep them private and complete every sign-in challenge.",
                    12,
                ),
                (
                    "Phishing and suspicious links",
                    "Recognise pressure tactics, verify a sender and report a suspicious message.",
                    10,
                ),
                (
                    "Handling sensitive data",
                    "Share only what the task requires, use approved storage and report a suspected leak.",
                    13,
                ),
            ],
            _ => &[],
        };
        outline
            .iter()
            .enumerate()
            .map(|(index, (title, content, minutes))| {
                let lesson_order = i32::try_from(index + 1).unwrap_or(i32::MAX);
                LessonOutline {
                    id: Uuid::new_v5(
                        &course.id,
                        format!("lesson:{lesson_order}").as_bytes(),
                    ),
                    course_id: course.id,
                    title: (*title).to_string(),
                    content: (*content).to_string(),
                    lesson_order,
                    duration_minutes: *minutes,
                }
            })
            .collect()
    }

    pub fn create_course(
        request: CreateCourseRequest,
    ) -> Result<Course> {
        let course = Course {
            id: Uuid::new_v4(),
            organization_id: None,
            title: request.title,
            description: request.description,
            category: request.category,
            difficulty: request.difficulty.unwrap_or_else(|| "beginner".to_string()),
            duration_minutes: request.duration_minutes.unwrap_or(0),
            thumbnail_url: request.thumbnail_url,
            is_mandatory: request.is_mandatory.unwrap_or(false),
            due_days: request.due_days,
            is_published: false,
            created_by: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        Ok(course)
    }

    pub fn publish_course(course: &mut Course) -> Result<()> {
        if course.title.is_empty() {
            return Err("Course title cannot be empty".to_string());
        }
        if course.duration_minutes <= 0 {
            return Err("Course duration must be positive".to_string());
        }
        course.is_published = true;
        course.updated_at = Utc::now();
        Ok(())
    }

    pub fn enroll_user(
        user_id: Uuid,
        course_id: Uuid,
    ) -> Result<Enrollment> {
        let enrollment = Enrollment {
            id: Uuid::new_v4(),
            user_id,
            course_id,
            progress_percent: 0.0,
            started_at: Utc::now(),
            completed_at: None,
            certificate_id: None,
        };
        Ok(enrollment)
    }

    pub fn track_progress(
        enrollment: &mut Enrollment,
        progress_percent: f32,
    ) -> Result<()> {
        let clamped = progress_percent.clamp(0.0, 100.0);
        enrollment.progress_percent = clamped;
        if (clamped - 100.0).abs() < f32::EPSILON {
            enrollment.completed_at = Some(Utc::now());
        }
        Ok(())
    }

    pub fn complete_course(
        enrollment: &mut Enrollment,
    ) -> Result<Certification> {
        enrollment.progress_percent = 100.0;
        enrollment.completed_at = Some(Utc::now());

        let verification_code = format!(
            "CERT-{}-{}-{}",
            Uuid::new_v4().to_string().split('-').next().unwrap_or("0000"),
            enrollment.user_id.to_string().split('-').next().unwrap_or("0000"),
            Utc::now().timestamp()
        );

        let cert = Certification {
            id: Uuid::new_v4(),
            user_id: enrollment.user_id,
            course_id: enrollment.course_id,
            issued_at: Utc::now(),
            valid_until: Some(Utc::now() + chrono::Duration::days(365 * 3)),
            credential_url: None,
            verification_code,
        };

        enrollment.certificate_id = Some(cert.id);
        Ok(cert)
    }
}
